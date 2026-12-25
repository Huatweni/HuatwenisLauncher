// Huatweni Presence: Discord Rich Presence for GTA VI under Huatweni's Launcher.
//
// A ViceHook plugin (mods\HuatweniPresence.asi). Its script reads the player's state once a second (what they are
// doing, the nearest named place) and a background thread sends it to the Discord client over its local IPC pipe.
// Settings: mods\HuatweniPresence.ini. Log: mods\HuatweniPresence.log.
#include <windows.h>

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cctype>
#include <cstring>
#include <ctime>
#include <mutex>
#include <string>
#include <thread>

#include "natives.h"
#include "places.h"

namespace {

HMODULE g_module;
std::wstring g_dir;  // the plugin's folder, with a trailing backslash

struct Config {
    std::string clientId;
    std::string largeImage = "logo";
    std::string largeText = "Huatweni Launcher";
    bool showLocation = true;
    // full: the game and what the player is doing; game: the game only; off: no presence.
    std::string mode = "full";
};
Config g_cfg;
// VIrage started this game for a benchmark; it closes the game when it is done.
bool g_benchmark = false;

std::mutex g_lock;
std::string g_details = "Loading into Leonida";
std::string g_state;
std::atomic<bool> g_dirty{true};
std::atomic<bool> g_quit{false};
std::thread g_ipc;
const long long g_started = static_cast<long long>(std::time(nullptr));

// --- small helpers ---------------------------------------------------------------------------------------------

void logLine(const char* fmt, ...) {
    static std::mutex m;
    std::lock_guard<std::mutex> g(m);
    FILE* f = _wfopen((g_dir + L"HuatweniPresence.log").c_str(), L"a");
    if (!f) return;
    SYSTEMTIME t;
    GetLocalTime(&t);
    fprintf(f, "%02d:%02d:%02d  ", t.wHour, t.wMinute, t.wSecond);
    va_list a;
    va_start(a, fmt);
    vfprintf(f, fmt, a);
    va_end(a);
    fputc('\n', f);
    fclose(f);
}

std::string iniGet(const wchar_t* key, const char* def) {
    wchar_t buf[512];
    std::wstring wdef(def, def + strlen(def));
    GetPrivateProfileStringW(L"presence", key, wdef.c_str(), buf, 512, (g_dir + L"HuatweniPresence.ini").c_str());
    char out[1024];
    int n = WideCharToMultiByte(CP_UTF8, 0, buf, -1, out, sizeof(out), nullptr, nullptr);
    std::string s = n > 0 ? std::string(out) : std::string(def);
    while (!s.empty() && (s.back() == ' ' || s.back() == '\t')) s.pop_back();
    while (!s.empty() && (s.front() == ' ' || s.front() == '\t')) s.erase(s.begin());
    return s;
}

void loadConfig() {
    const std::wstring ini = g_dir + L"HuatweniPresence.ini";
    if (GetFileAttributesW(ini.c_str()) == INVALID_FILE_ATTRIBUTES) {
        FILE* f = _wfopen(ini.c_str(), L"w");
        if (f) {
            fputs("; Turn Discord status off in Settings > Tools > Discord status.\n"
                  "[presence]\nclient_id=\nlarge_image=logo\nlarge_text=Huatweni Launcher\nshow_location=1\nmode=full\n",
                  f);
            fclose(f);
        }
    }
    g_cfg.clientId = iniGet(L"client_id", "");
    g_cfg.largeImage = iniGet(L"large_image", "logo");
    g_cfg.largeText = iniGet(L"large_text", "Huatweni Launcher");
    g_cfg.showLocation = iniGet(L"show_location", "1") != "0";
    g_cfg.mode = iniGet(L"mode", "full");
    for (auto& c : g_cfg.mode) c = static_cast<char>(tolower(static_cast<unsigned char>(c)));
    if (g_cfg.mode != "game" && g_cfg.mode != "off") g_cfg.mode = "full";
}

// VIrage sets one of these to 1 in the game it starts: a benchmark run, or its route scout.
bool benchmarkRun() {
    for (const wchar_t* name : {L"VIRAGE_FLIGHT", L"VIRAGE_SCOUT"}) {
        wchar_t v[4] = {};
        if (GetEnvironmentVariableW(name, v, 4) == 1 && v[0] == L'1') return true;
    }
    return false;
}

std::string jsonEscape(const std::string& s) {
    std::string o;
    for (unsigned char c : s) {
        if (c == '"' || c == '\\') o += '\\', o += static_cast<char>(c);
        else if (c < 0x20) { char b[8]; snprintf(b, sizeof b, "\\u%04x", c); o += b; }
        else o += static_cast<char>(c);
    }
    return o;
}

// --- Discord IPC (runs on its own thread) ----------------------------------------------------------------------

bool writeFrame(HANDLE pipe, int op, const std::string& json) {
    std::string buf(8 + json.size(), '\0');
    int32_t hdr[2] = {op, static_cast<int32_t>(json.size())};
    memcpy(&buf[0], hdr, 8);
    memcpy(&buf[8], json.data(), json.size());
    DWORD wrote = 0;
    return WriteFile(pipe, buf.data(), static_cast<DWORD>(buf.size()), &wrote, nullptr) && wrote == buf.size();
}

// Reads every frame waiting on the pipe; answers pings. False if the pipe broke or Discord closed it.
bool drain(HANDLE pipe, std::string* last = nullptr) {
    for (;;) {
        DWORD avail = 0;
        if (!PeekNamedPipe(pipe, nullptr, 0, nullptr, &avail, nullptr)) return false;
        if (avail < 8) return true;
        int32_t hdr[2];
        DWORD got = 0;
        if (!ReadFile(pipe, hdr, 8, &got, nullptr) || got != 8) return false;
        if (hdr[1] < 0 || hdr[1] > (1 << 20)) return false;
        std::string body(static_cast<size_t>(hdr[1]), '\0');
        DWORD read = 0;
        while (read < static_cast<DWORD>(hdr[1])) {
            DWORD n = 0;
            if (!ReadFile(pipe, &body[read], hdr[1] - read, &n, nullptr) || n == 0) return false;
            read += n;
        }
        if (last) *last = body;
        if (hdr[0] == 2) return false;                       // close
        if (hdr[0] == 3 && !writeFrame(pipe, 4, body)) return false;  // ping -> pong
    }
}

HANDLE connectDiscord() {
    for (int i = 0; i < 10; ++i) {
        wchar_t name[64];
        swprintf(name, 64, L"\\\\.\\pipe\\discord-ipc-%d", i);
        HANDLE h = CreateFileW(name, GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
        if (h != INVALID_HANDLE_VALUE) return h;
    }
    return INVALID_HANDLE_VALUE;
}

std::string activityJson() {
    std::string details, state;
    {
        std::lock_guard<std::mutex> g(g_lock);
        details = g_details;
        state = g_state;
    }
    std::string a = "{\"type\":0";
    // Game only: Discord shows "Playing" with the time, nothing about what the player does.
    if (g_cfg.mode == "game") details.clear(), state.clear();
    if (!details.empty()) a += ",\"details\":\"" + jsonEscape(details) + "\"";
    if (!state.empty()) a += ",\"state\":\"" + jsonEscape(state) + "\"";
    a += ",\"timestamps\":{\"start\":" + std::to_string(g_started) + "}";
    a += ",\"assets\":{\"large_image\":\"" + jsonEscape(g_cfg.largeImage) + "\",\"large_text\":\"" +
         jsonEscape(g_cfg.largeText) + "\"}}";
    return a;
}

void ipcThread() {
    if (g_cfg.mode == "off") {
        logLine("mode=off in HuatweniPresence.ini: Discord presence is off");
        return;
    }
    if (g_cfg.clientId.empty()) {
        logLine("no client_id in HuatweniPresence.ini: Discord presence is off");
        return;
    }
    unsigned nonce = 0;
    bool warned = false;
    while (!g_quit) {
        HANDLE pipe = connectDiscord();
        if (pipe == INVALID_HANDLE_VALUE) {
            if (!warned) logLine("Discord is not running (no IPC pipe); looking again every 15 s"), warned = true;
            for (int i = 0; i < 150 && !g_quit; ++i) Sleep(100);
            continue;
        }
        warned = false;
        std::string reply;
        bool ok = writeFrame(pipe, 0, "{\"v\":1,\"client_id\":\"" + jsonEscape(g_cfg.clientId) + "\"}");
        for (int i = 0; ok && i < 50; ++i) {  // wait up to 5 s for READY
            ok = drain(pipe, &reply);
            if (!reply.empty()) break;
            Sleep(100);
        }
        if (!ok || reply.find("\"READY\"") == std::string::npos) {
            logLine("Discord refused the handshake: %s", reply.empty() ? "(no reply)" : reply.c_str());
            CloseHandle(pipe);
            for (int i = 0; i < 300 && !g_quit; ++i) Sleep(100);
            continue;
        }
        logLine("connected to Discord");
        g_dirty = true;
        auto lastSent = std::chrono::steady_clock::now() - std::chrono::seconds(60);
        while (!g_quit) {
            // Discord allows about 5 updates per 20 s: send a change at most every 4 s.
            if (g_dirty && std::chrono::steady_clock::now() - lastSent >= std::chrono::seconds(4)) {
                g_dirty = false;
                const std::string cmd = "{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":" +
                                        std::to_string(GetCurrentProcessId()) + ",\"activity\":" + activityJson() +
                                        "},\"nonce\":\"" + std::to_string(++nonce) + "\"}";
                if (!writeFrame(pipe, 1, cmd)) break;
                lastSent = std::chrono::steady_clock::now();
            }
            reply.clear();
            if (!drain(pipe, &reply)) break;
            if (reply.find("\"evt\":\"ERROR\"") != std::string::npos) logLine("Discord: %s", reply.c_str());
            Sleep(250);
        }
        if (!g_quit) logLine("lost the Discord connection; reconnecting");
        CloseHandle(pipe);
    }
}

// --- reading the game (script thread) ----------------------------------------------------------------------------

const Place* nearest(float x, float y, int kind, float within) {
    const Place* best = nullptr;
    float bestD = within * within;
    for (const Place& p : kPlaces) {
        if (p.kind != kind) continue;
        const float dx = p.x - x, dy = p.y - y, d = dx * dx + dy * dy;
        if (d < bestD) bestD = d, best = &p;
    }
    return best;
}

std::string placeName(const Vector3& at) {
    const Place* hood = nearest(at.x, at.y, kHood, 700.0f);
    const Place* town = nearest(at.x, at.y, kTown, 2600.0f);
    if (hood && town && strcmp(hood->in, town->name) != 0) {
        // The nearest neighbourhood belongs to a town; prefer naming that town.
        for (const Place& p : kPlaces)
            if (p.kind == kTown && !strcmp(p.name, hood->in)) { town = &p; break; }
    }
    if (hood && town) return std::string(hood->name) + ", " + town->name;
    if (hood) return std::string(hood->name) + (hood->in[0] ? std::string(", ") + hood->in : "");
    if (town) return town->name;
    const Place* county = nearest(at.x, at.y, kCounty, 6000.0f);
    if (county) return county->name;
    return "Leonida";
}

// The game's name hash (Jenkins one-at-a-time over the lower-case name), as model names are hashed.
constexpr uint32_t joaat(const char* name) {
    uint32_t h = 0;
    for (; *name; ++name) {
        const char c = (*name >= 'A' && *name <= 'Z') ? static_cast<char>(*name + 32) : *name;
        h += static_cast<unsigned char>(c);
        h += h << 10;
        h ^= h >> 6;
    }
    h += h << 3;
    h ^= h >> 11;
    h += h << 15;
    return h;
}

// Who the player is, by the model GET_ENTITY_MODEL gives. The game reports the story models as 0x1545B75D
// (Jason) and 0x3F959856 (Lucia), the low half of the ids in HuatweniMenu's restore_point.ini (jason_latest=
// FBF1DAE41545B75D, lucia_latest=6B13B6B43F959856); 0x1545B75D seen as Jason in HuatweniPresence.log. The names
// peds.txt lists (player_story000_00/_01) hash to other values, kept in case a build reports those. "" otherwise.
const char* protagonist(Hash model) {
    const uint32_t m = static_cast<uint32_t>(model);
    if (m == 0x3F959856u || m == joaat("player_story000_00")) return "Lucia";
    if (m == 0x1545B75Du || m == joaat("player_story000_01")) return "Jason";
    return "";
}

struct Reader {
    float stillFor = 0.0f;  // seconds the player has barely moved
    Hash lastModel = 0;
    Vector3 last{};
    bool haveLast = false;

    void tick(float dt) {
        const Ped me = PLAYER::PLAYER_PED_ID();
        if (!me.valid()) return publish("Loading into Leonida", "");
        const Vector3 at = ENTITY::GET_ENTITY_COORDS(me, FALSE);
        if (haveLast) {
            const float dx = at.x - last.x, dy = at.y - last.y, dz = at.z - last.z;
            stillFor = (dx * dx + dy * dy + dz * dz < 0.25f) ? stillFor + dt : 0.0f;
        }
        last = at, haveLast = true;

        std::string what;
        const float speed = ENTITY::GET_ENTITY_SPEED(me);
        if (PLAYER::IS_PLAYER_DEAD(PLAYER::GET_PLAYER_INDEX())) {
            what = "Wasted";
        } else if (PED::IS_PED_IN_ANY_VEHICLE(me, FALSE, FALSE, FALSE)) {
            const Vehicle v = PED::GET_VEHICLE_PED_IS_USING(me, FALSE);
            const Hash model = v.valid() ? ENTITY::GET_ENTITY_MODEL(v) : 0;
            if (model && VEHICLE::IS_THIS_MODEL_A_BOAT(model)) what = speed > 1.0f ? "Out on a boat" : "Chilling on a boat";
            else if (model && VEHICLE::IS_THIS_MODEL_A_TRAIN(model)) what = "Riding the train";
            else if (at.z > 140.0f && speed > 12.0f) what = "Flying";
            else if (PED::IS_PED_ON_ANY_BIKE(me)) what = speed < 1.0f && stillFor > 20.0f ? "Parked up" : "Riding";
            else if (speed < 1.0f && stillFor > 20.0f) what = "Parked up";
            else if (speed > 36.0f) what = "Speeding";
            else if (speed < 1.0f) what = "Stopped";
            else what = "Driving";
        } else if (PED::IS_PED_SWIMMING_UNDER_WATER(me)) {
            what = "Diving";
        } else if (PED::IS_PED_SWIMMING(me)) {
            what = "Swimming";
        } else if (PED::IS_PED_IN_PARACHUTE_FREE_FALL(me) || (PED::GET_PED_PARACHUTE_STATE(me) >= 0 && at.z > 60.0f && speed > 5.0f)) {
            what = "Skydiving";
        } else if (PED::IS_PED_SHOOTING(me) || PED::IS_PED_IN_COMBAT(me, Entity{})) {
            what = "In a shootout";
        } else if (PED::IS_PED_CLIMBING(me) || PED::_IS_PED_CLIMBING_LADDER(me)) {
            what = "Climbing";
        } else if (TASK::IS_PED_SPRINTING(me)) {
            what = "Running";
        } else if (TASK::IS_PED_RUNNING(me)) {
            what = "Jogging";
        } else if (TASK::IS_PED_WALKING(me)) {
            what = "Walking around";
        } else if (stillFor > 30.0f) {
            what = "Chilling";
        } else {
            what = "Exploring";
        }

        const Hash model = ENTITY::GET_ENTITY_MODEL(me);
        const std::string who = protagonist(model);
        if (model != lastModel) {
            logLine("player model 0x%08X: %s", static_cast<unsigned>(model), who.empty() ? "not Jason or Lucia" : who.c_str());
            lastModel = model;
        }
        // "Driving as Jason", "Exploring as Lucia"; then the wanted stars.
        if (!who.empty()) what += " as " + who;
        const int wanted = PLAYER::GET_PLAYER_WANTED_LEVEL(me);
        if (wanted > 0 && wanted <= 5 && what.rfind("Wasted", 0) != 0) {
            what += " \xC2\xB7 ";  // " · "
            for (int i = 0; i < wanted; ++i) what += "\xE2\x98\x85";  // ★
        }
        publish(what, g_cfg.showLocation ? placeName(at) : "");
    }

    static void publish(const std::string& details, const std::string& state) {
        std::lock_guard<std::mutex> g(g_lock);
        if (details == g_details && state == g_state) return;
        g_details = details, g_state = state;
        g_dirty = true;
    }
};

void scriptMain() {
    Reader reader;
    auto prev = std::chrono::steady_clock::now();
    for (;;) {
        WAIT(1000);
        const auto now = std::chrono::steady_clock::now();
        const float dt = std::chrono::duration<float>(now - prev).count();
        prev = now;
        reader.tick(dt);
    }
}

}  // namespace

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_module = module;
        DisableThreadLibraryCalls(module);
        wchar_t path[MAX_PATH];
        GetModuleFileNameW(module, path, MAX_PATH);
        g_dir = path;
        g_dir.erase(g_dir.find_last_of(L"\\/") + 1);
        loadConfig();
        logLine("Huatweni Presence loaded (client_id %s)", g_cfg.clientId.empty() ? "not set" : "set");
        g_benchmark = benchmarkRun();
        if (g_benchmark) {
            g_details = "Benchmarking..";
            logLine("VIrage benchmark: the status says %s", g_details.c_str());
        }
        g_ipc = std::thread(ipcThread);
        // In a benchmark there is nothing to read from the game, so no script runs beside it.
        if (!g_benchmark) scriptRegister(module, scriptMain);
    } else if (reason == DLL_PROCESS_DETACH) {
        g_quit = true;
        if (!g_benchmark) scriptUnregister(module);
        // Joining in DllMain would deadlock on the loader lock: the thread sees g_quit and ends by itself.
        (void)reserved;
        if (g_ipc.joinable()) g_ipc.detach();
    }
    return TRUE;
}
