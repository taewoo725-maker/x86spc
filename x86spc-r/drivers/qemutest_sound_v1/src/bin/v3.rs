// made in Kim.T.W. 수정일 : 2026-12-19
//! QEMUTESTSND_v3.DRV — init 안에서 영영 멈춘다 (감시 타이머·시도 중 표시 → 다음 부팅에 건너뛰기)
#![cfg_attr(target_os = "uefi", no_std)]
#![cfg_attr(target_os = "uefi", no_main)]

drv_qemutest_sound_v1::sound_bin!(drv_qemutest_sound_v1::Mode::Hang, 3);
