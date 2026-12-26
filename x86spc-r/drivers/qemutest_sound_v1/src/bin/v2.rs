// made in Kim.T.W. 수정일 : 2026-12-19
//! QEMUTESTSND_v2.DRV — init 이 -5 를 돌려줌 (같은 부팅에서 내장 표로)
#![cfg_attr(target_os = "uefi", no_std)]
#![cfg_attr(target_os = "uefi", no_main)]

drv_qemutest_sound_v1::sound_bin!(drv_qemutest_sound_v1::Mode::Fail, 2);
