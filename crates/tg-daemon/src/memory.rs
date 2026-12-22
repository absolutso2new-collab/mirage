use tg_core::ipc::TrimRamResponse;

#[cfg(windows)]
use windows_sys::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Получить текущий объем Working Set (ОЗУ) процесса в байтах.
#[cfg(windows)]
pub fn get_working_set_bytes() -> u64 {
    unsafe {
        let handle = GetCurrentProcess();
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let success = K32GetProcessMemoryInfo(
            handle,
            &mut counters as *mut PROCESS_MEMORY_COUNTERS,
            cb,
        );
        if success != 0 {
            counters.WorkingSetSize as u64
        } else {
            0
        }
    }
}

#[cfg(not(windows))]
pub fn get_working_set_bytes() -> u64 {
    0
}

/// Выполнить сброс неиспользуемых страниц памяти (EmptyWorkingSet).
pub fn trim_working_set() -> TrimRamResponse {
    let before_bytes = get_working_set_bytes();
    #[cfg(windows)]
    let trimmed = unsafe {
        let handle = GetCurrentProcess();
        K32EmptyWorkingSet(handle) != 0
    };
    #[cfg(not(windows))]
    let trimmed = false;

    let after_bytes = get_working_set_bytes();
    TrimRamResponse {
        before_bytes,
        after_bytes,
        trimmed,
    }
}

/// Форматировать байты в строку мегабайт, например "5.42 MB".
pub fn format_mb(bytes: u64) -> String {
    format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// Управляет приоритетом планировщика CPU и Windows EcoQoS + Memory Priority:
/// `background = true` снижает конкуренцию с играми/системой, `background = false`
/// возвращает нормальный приоритет на время активного VoIP-звонка.
#[cfg(windows)]
pub fn apply_daemon_qos(background: bool) {
    use windows_sys::Win32::System::Threading::{
        SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    };

    #[repr(C)]
    struct ProcessPowerThrottlingState {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }

    #[repr(C)]
    struct MemoryPriorityInformation {
        memory_priority: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetProcessInformation(
            hprocess: *mut std::ffi::c_void,
            process_information_class: i32,
            process_information: *const std::ffi::c_void,
            process_information_size: u32,
        ) -> i32;
    }

    const PROCESS_MEMORY_PRIORITY_CLASS: i32 = 0;
    const PROCESS_POWER_THROTTLING_CLASS: i32 = 4;
    const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x1;
    const MEMORY_PRIORITY_LOW: u32 = 3;
    const MEMORY_PRIORITY_NORMAL: u32 = 5;

    unsafe {
        let handle = GetCurrentProcess();
        let prio = if background {
            BELOW_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let _ = SetPriorityClass(handle, prio);

        let throttling = ProcessPowerThrottlingState {
            version: 1,
            control_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            state_mask: if background {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        let _ = SetProcessInformation(
            handle,
            PROCESS_POWER_THROTTLING_CLASS,
            (&throttling as *const ProcessPowerThrottlingState).cast(),
            std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
        );

        let mem_prio = MemoryPriorityInformation {
            memory_priority: if background {
                MEMORY_PRIORITY_LOW
            } else {
                MEMORY_PRIORITY_NORMAL
            },
        };
        let _ = SetProcessInformation(
            handle,
            PROCESS_MEMORY_PRIORITY_CLASS,
            (&mem_prio as *const MemoryPriorityInformation).cast(),
            std::mem::size_of::<MemoryPriorityInformation>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_daemon_qos(_background: bool) {}

/// Понижает приоритет планировщика CPU и включает Windows EcoQoS + Low Memory Priority,
/// чтобы фоновый демон не конкурировал с полноэкранными играми (CS2 и т.п.).
pub fn apply_daemon_background_qos() {
    apply_daemon_qos(true);
}
