# TEST7 frame generation checks

VODKA 0.7.1 README and scripts/get-runtimes.ps1 lines 112–118 pair Streamline and DLSS-G with a separate [Universal MFG-Unlocker v1.7.3](https://github.com/dashdogy/MFG-Unlocker/releases/tag/v1.7.3) download for RTX 20/30/40. TEST7 can use its automatic Ada path on RTX 40. Do not promise every multiplier.

Verify MFGUnlocker-v1.7.3.zip SHA-256 004A22747FD00AA0EA906B5D9A6F2F7EF35578631B7F3849DA73CBA811CD1222 before extracting only MFGUnlocker.dll. Require SHA-256 AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C before installation. Both local VODKA mfg/MFGUnlocker.dll and legacy bin/winmm.dll match. Keep the binary out of distributions pending rights review of embedded Intel XeSS shader data excluded by the upstream NOTICE.md.

Use bin/mfg/MFGUnlocker.dll. apps/larp/src/mods.rs searches bin/mfg then root mfg before local app data and bin/winmm.dll. Avoid duplicates and preserve unknown proxies. On mismatch or offline skip the component and explain the retry. Test after restart with DLSS FG 2x and confirm actual output via runtime counters. TEST7 gameplay remains unverified.
