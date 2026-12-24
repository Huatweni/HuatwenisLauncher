# Driving presets

Open Home and page through **My presets**. Personal files appear first. The launcher includes nine profiles at compile time. Installing or updating it never writes these defaults into your presets folder. A personal file with the same preset key takes priority. Export creates a normal personal preset, which keeps the receiving PC's display resolution when applied.

## Choosing a profile

- **Huatweni 7 Native FPS VRR** keeps the original native DLAA image and uses Auto VRR. The different name keeps the old manual preset available on existing installations.
- **Huatweni 8 Stable 30** keeps 7's Series S settings, 100% view distance, 50% traffic and crowds, and shadow settings. It uses DLSS Quality K and targets 30 real frames per second without generation. A previous native session logged 27.6 fps at about 95% GPU use and 5.4 ms of preparation per frame. Lower internal resolution should give the GPU more time. A steady 30 downtown remains unverified.
- **YouTube1** requests 2560x1440 even on a different monitor. It uses Series S, DLSS Quality K, no ray reconstruction, DLSS 2x generation, Reflex and frame warp, 80% view distance and 75% traffic and crowds. It allows tearing with VSync off. Depth of field, motion blur, heat haze, vignette and neural rendering are off. Weather and rain fixes are on.

## 165 Hz

Auto VRR leaves headroom below refresh. At 165 Hz the launcher's integer base limits are 157 fps without generation and 78 fps with 2x. The explicit shown-frame cap (LARP_FRAME_CAP) uses the active multiplier. Stable 30 uses manual 30 base and 30 shown. YouTube1 uses manual 60 base and 120 shown. These targets work within VRR range, or with low framerate compensation at 30. Without VRR, try 120 Hz and VSync with tearing disabled for even repeats at 30, 60 and 120.

## Mapping the RawFrame RTX 3070 8 GB profile

The exported 0.9.0 JSON specifies 1080p. YouTube1 uses the requested 1440p change. Defaults below were checked against the available 0.9.2 source used for the later play session.

- Both use NIS at 0.2. The JSON omits sharpening strength. Its null mipBias leaves the global bias alone. Vodka defaults to Sharp, retaining the title's secondary bias (about -1.58 at Quality). YouTube1 uses LARP_SECONDARY_MIP_BIAS=raw to keep it. The launcher's usual steady curve targets -1.0 at Quality. The sharper setting may show more shimmer.
- Null streamBudget, cardBudget, keptMipsMb and dstorageCacheGb leave automatic sizing in place. Zero stream and card values here mean automatic. Vodka's kept mip limit starts at 1/24 of target memory, bounded to 128-512 MiB. This engine can keep more on larger cards or when memory is free. No fixed 8 GB allocation is imposed.
- Hardware RT uses the normal hardware path. There is no separate RT backend selector or dlssInt8 auto-precision control. Full prewarm is the closest match to prepareMode full and lazyPipelines false. Eight recording workers are requested. The expanded recorder path turns async compute off internally, including in the inspected Vodka source, so asyncCompute true cannot be guaranteed.
- The separate 25% color_filter, dark_edges off and aim_vignette off controls have no exact equivalents. General vignette is off. Vodka's live frame_pacing on switch has no direct equivalent. The launcher uses the explicit caps above.
- The original disables useMfgUnlocker and supplies an empty path. This preset enables the installed helper for 2x generation on RTX 30 cards. The combination with frame warp is explicitly allowed. Availability and stability depend on the driver and installed components.
- Intro skipping uses movies=intro. Personal settings retain control of first_person, ultimateEdition, viceCityPack, perfOverlay, dsInput, dsTriggers, dsTriggerStrength, dsLightbar and dsHaptics. The preset does not set hidePipelineBanner, autoMinimize, autoRuntimes, gameLanguage, ultrawide, disableNativeMods, noLetterbox or gpuCrashDiagnostics. Those launch policies and display choices have no direct preset mapping.
