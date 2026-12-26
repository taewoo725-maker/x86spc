// made in Kim.T.W. 수정일 : 2026-12-19
//! QEMUTESTSND_v1.DRV — 됨 (코덱에 verb 를 보내 확인하고 0)
#![cfg_attr(target_os = "uefi", no_std)]
#![cfg_attr(target_os = "uefi", no_main)]

drv_qemutest_sound_v1::sound_bin!(drv_qemutest_sound_v1::Mode::Ok, 1);
