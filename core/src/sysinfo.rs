//! 系统硬件信息采集（`CCPUUsage`、`CPdhCpuFreq`、`CPdhGPUUsage`、`CPdhDiskUsage`
//! 与内存状态读取的 Rust 实现）。

#![cfg(windows)]

use std::ffi::c_void;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Performance::{
    PdhAddCounterW, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_FMT_COUNTERVALUE,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_MORE_DATA,
};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::GetSystemTimes;

use crate::util::to_wide_leak;

const ERROR_SUCCESS: u32 = 0;

// ----------------------------------------------------------------------
// PDH 查询封装（对应 CPdhQuery）
// ----------------------------------------------------------------------

struct PdhQuery {
    query: isize,
    counter: isize,
    initialized: bool,
    path: Vec<u16>, // 以 0 结尾
}

impl PdhQuery {
    fn new(counter_path: &str) -> Self {
        let mut path: Vec<u16> = counter_path.encode_utf16().collect();
        path.push(0);
        let mut q = Self {
            query: 0,
            counter: 0,
            initialized: false,
            path,
        };
        q.initialize();
        q
    }

    fn initialize(&mut self) -> bool {
        if self.initialized {
            return true;
        }
        unsafe {
            let mut query: isize = 0;
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != ERROR_SUCCESS {
                return false;
            }
            self.query = query;
            let mut counter: isize = 0;
            let mut status = PdhAddCounterW(query, self.path.as_ptr(), 0, &mut counter);
            if status != ERROR_SUCCESS {
                status = PdhAddEnglishCounterW(query, self.path.as_ptr(), 0, &mut counter);
                if status != ERROR_SUCCESS {
                    PdhCloseQuery(query);
                    self.query = 0;
                    return false;
                }
            }
            self.counter = counter;
            PdhCollectQueryData(query);
            self.initialized = true;
            true
        }
    }

    fn query_value(&mut self) -> Option<f64> {
        if !self.initialized {
            return None;
        }
        unsafe {
            PdhCollectQueryData(self.query);
            let mut value: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            let mut value_type: u32 = 0;
            let status =
                PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, &mut value_type, &mut value);
            if status != ERROR_SUCCESS {
                return None;
            }
            Some(value.Anonymous.doubleValue)
        }
    }

    fn query_values(&mut self) -> Option<Vec<(String, f64)>> {
        if !self.initialized {
            return None;
        }
        unsafe {
            PdhCollectQueryData(self.query);
            let mut buffer_size: u32 = 0;
            let mut item_count: u32 = 0;
            let status = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                std::ptr::null_mut(),
            );
            if status != PDH_MORE_DATA {
                return None;
            }
            let words = ((buffer_size as usize) + 7) / 8;
            let mut buffer: Vec<u64> = vec![0u64; words.max(1)];
            let status = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
            let items = std::slice::from_raw_parts(
                buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
                item_count as usize,
            );
            let mut result = Vec::with_capacity(items.len());
            for item in items {
                let name = if item.szName.is_null() {
                    String::new()
                } else {
                    let mut len = 0usize;
                    while *item.szName.add(len) != 0 {
                        len += 1;
                    }
                    String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, len))
                };
                result.push((name, item.FmtValue.Anonymous.doubleValue));
            }
            Some(result)
        }
    }
}

impl Drop for PdhQuery {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

// ----------------------------------------------------------------------
// CPU 利用率
// ----------------------------------------------------------------------

fn filetime_to_u64(t: &FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

pub struct TmCpuUsage {
    prev_idle: FILETIME,
    prev_kernel: FILETIME,
    prev_user: FILETIME,
    pdh: PdhQuery,
}

impl TmCpuUsage {
    fn create(win_major_version: i32) -> Self {
        // 与 C++ CPdhCPUUsage 构造逻辑一致：Win10 及以上使用 Processor Utility，否则 Processor Time
        let counter = if win_major_version >= 10 {
            "\\Processor Information(_Total)\\% Processor Utility"
        } else {
            "\\Processor Information(_Total)\\% Processor Time"
        };
        Self {
            prev_idle: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            prev_kernel: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            prev_user: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            pdh: PdhQuery::new(counter),
        }
    }

    fn get_by_system_times(&mut self) -> i32 {
        let mut idle: FILETIME = unsafe { std::mem::zeroed() };
        let mut kernel: FILETIME = unsafe { std::mem::zeroed() };
        let mut user: FILETIME = unsafe { std::mem::zeroed() };
        unsafe {
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
        }
        let idle_delta = filetime_to_u64(&idle).wrapping_sub(filetime_to_u64(&self.prev_idle)) as i64;
        let kernel_delta =
            filetime_to_u64(&kernel).wrapping_sub(filetime_to_u64(&self.prev_kernel)) as i64;
        let user_delta = filetime_to_u64(&user).wrapping_sub(filetime_to_u64(&self.prev_user)) as i64;

        let cpu_usage = if kernel_delta + user_delta == 0 {
            0
        } else {
            (((kernel_delta + user_delta - idle_delta) * 100) / (kernel_delta + user_delta)).abs() as i32
        };
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;
        cpu_usage
    }

    fn get(&mut self, use_cpu_time: bool) -> i32 {
        if use_cpu_time {
            self.get_by_system_times()
        } else if let Some(value) = self.pdh.query_value() {
            let mut cpu_usage = value as i32;
            if cpu_usage > 100 {
                cpu_usage = 100;
            }
            cpu_usage
        } else {
            self.get_by_system_times()
        }
    }
}

#[no_mangle]
pub extern "C" fn tm_sys_cpu_usage_create(win_major_version: i32) -> *mut TmCpuUsage {
    Box::into_raw(Box::new(TmCpuUsage::create(win_major_version)))
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_cpu_usage_destroy(handle: *mut TmCpuUsage) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_cpu_usage_get(handle: *mut TmCpuUsage, use_cpu_time: i32) -> i32 {
    match handle.as_mut() {
        Some(h) => h.get(use_cpu_time != 0),
        None => 0,
    }
}

// ----------------------------------------------------------------------
// CPU 频率
// ----------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPowerInformation {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

const PROCESSOR_INFORMATION_LEVEL: i32 = 11;

#[link(name = "powrprof")]
extern "system" {
    fn CallNtPowerInformation(
        information_level: i32,
        input_buffer: *const c_void,
        input_buffer_length: u32,
        output_buffer: *mut c_void,
        output_buffer_length: u32,
    ) -> i32;
}

pub struct TmCpuFreq {
    pdh: PdhQuery,
    max_cpu_freq: f32,
}

impl TmCpuFreq {
    fn create() -> Self {
        let pdh = PdhQuery::new("\\Processor Information(_Total)\\% Processor Performance");
        let mut max_cpu_freq = 0.0f32;
        unsafe {
            let mut si: SYSTEM_INFO = std::mem::zeroed();
            GetSystemInfo(&mut si);
            let count = si.dwNumberOfProcessors.max(1) as usize;
            let mut info = vec![ProcessorPowerInformation::default(); count];
            let status = CallNtPowerInformation(
                PROCESSOR_INFORMATION_LEVEL,
                std::ptr::null(),
                0,
                info.as_mut_ptr() as *mut c_void,
                (std::mem::size_of::<ProcessorPowerInformation>() * count) as u32,
            );
            if status >= 0 {
                for item in &info {
                    let freq = item.max_mhz as f32 / 1000.0;
                    if freq > max_cpu_freq {
                        max_cpu_freq = freq;
                    }
                }
            }
        }
        Self { pdh, max_cpu_freq }
    }

    fn get(&mut self) -> Option<f32> {
        let value = self.pdh.query_value()?;
        Some((value / 100.0) as f32 * self.max_cpu_freq)
    }
}

#[no_mangle]
pub extern "C" fn tm_sys_cpu_freq_create() -> *mut TmCpuFreq {
    Box::into_raw(Box::new(TmCpuFreq::create()))
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_cpu_freq_destroy(handle: *mut TmCpuFreq) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_cpu_freq_get(handle: *mut TmCpuFreq, out_freq: *mut f32) -> i32 {
    if handle.is_null() || out_freq.is_null() {
        return 0;
    }
    match (*handle).get() {
        Some(freq) => {
            *out_freq = freq;
            1
        }
        None => 0,
    }
}

// ----------------------------------------------------------------------
// GPU 利用率
// ----------------------------------------------------------------------

pub struct TmGpuUsage {
    pdh: PdhQuery,
}

impl TmGpuUsage {
    fn get(&mut self) -> Option<i32> {
        if !self.pdh.initialized {
            return None;
        }
        let items = self.pdh.query_values()?;
        if items.is_empty() {
            return None;
        }
        // 同 Windows 任务管理器：按引擎类型（实例名最后一个 '_' 之后部分）分组求和，取最大值
        let mut map: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
        for (name, value) in items {
            let key = match name.rfind('_') {
                Some(index) => name[index + 1..].to_string(),
                None => name,
            };
            *map.entry(key).or_insert(0.0) += value;
        }
        let max_value = map
            .values()
            .cloned()
            .fold(0.0f64, |acc, v| if v > acc { v } else { acc });
        let usage = ((max_value + 0.5) as i32).clamp(0, 100);
        Some(usage)
    }
}

#[no_mangle]
pub extern "C" fn tm_sys_gpu_usage_create() -> *mut TmGpuUsage {
    Box::into_raw(Box::new(TmGpuUsage {
        pdh: PdhQuery::new("\\GPU Engine(*)\\Utilization Percentage"),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_gpu_usage_destroy(handle: *mut TmGpuUsage) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_gpu_usage_get(handle: *mut TmGpuUsage, out_usage: *mut i32) -> i32 {
    if handle.is_null() || out_usage.is_null() {
        return 0;
    }
    match (*handle).get() {
        Some(usage) => {
            *out_usage = usage;
            1
        }
        None => 0,
    }
}

// ----------------------------------------------------------------------
// 磁盘利用率
// ----------------------------------------------------------------------

pub struct TmDiskUsage {
    pdh: PdhQuery,
    available: bool,
    disk_names: Vec<String>,
}

impl TmDiskUsage {
    fn create() -> Self {
        let mut this = Self {
            pdh: PdhQuery::new("\\PhysicalDisk(*)\\% Idle Time"),
            available: false,
            disk_names: Vec::new(),
        };
        this.available = this.pdh.initialized;
        if this.available {
            // 预热并提取磁盘实例名
            let _ = this.pdh.query_values();
            if let Some(values) = this.pdh.query_values() {
                this.disk_names = values.into_iter().map(|(name, _)| name).collect();
            }
        }
        this
    }

    fn calculate_utilization(idle_time: f64) -> i32 {
        let mut idle = idle_time;
        if idle > 100.0 {
            idle = 100.0;
        }
        idle = idle.clamp(0.0, 100.0);
        (100.0 - idle + 0.5) as i32
    }

    fn get(&mut self, disk_index: i32) -> Option<i32> {
        if !self.available {
            return None;
        }
        let values = self.pdh.query_values()?;
        if values.is_empty() {
            return None;
        }
        if disk_index >= 0 && (disk_index as usize) < values.len() {
            Some(Self::calculate_utilization(values[disk_index as usize].1))
        } else {
            None
        }
    }

    fn find_disk_index(&self, name: &str) -> i32 {
        self.disk_names
            .iter()
            .position(|n| n == name)
            .map(|i| i as i32)
            .unwrap_or(-1)
    }
}

#[no_mangle]
pub extern "C" fn tm_sys_disk_usage_create() -> *mut TmDiskUsage {
    Box::into_raw(Box::new(TmDiskUsage::create()))
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_disk_usage_destroy(handle: *mut TmDiskUsage) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_disk_usage_get(
    handle: *mut TmDiskUsage,
    disk_index: i32,
    out_usage: *mut i32,
) -> i32 {
    if handle.is_null() || out_usage.is_null() {
        return 0;
    }
    match (*handle).get(disk_index) {
        Some(usage) => {
            *out_usage = usage;
            1
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_disk_usage_disk_count(handle: *const TmDiskUsage) -> i32 {
    handle
        .as_ref()
        .map(|h| h.disk_names.len() as i32)
        .unwrap_or(0)
}

/// 对应 C++ `CPdhDiskUsage::m_isAvailable`（PDH 查询是否初始化成功）。
#[no_mangle]
pub unsafe extern "C" fn tm_sys_disk_usage_is_available(handle: *const TmDiskUsage) -> i32 {
    handle.as_ref().map(|h| h.available as i32).unwrap_or(0)
}

/// 返回指定序号的磁盘名称（新分配的 UTF-16 字符串，调用方用 `tm_string_free` 释放）。
#[no_mangle]
pub unsafe extern "C" fn tm_sys_disk_usage_disk_name(
    handle: *const TmDiskUsage,
    index: i32,
) -> *mut u16 {
    match handle.as_ref() {
        Some(h) if index >= 0 && (index as usize) < h.disk_names.len() => {
            to_wide_leak(&h.disk_names[index as usize])
        }
        _ => to_wide_leak(""),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_sys_disk_usage_find_index(
    handle: *const TmDiskUsage,
    name: *const u16,
) -> i32 {
    match handle.as_ref() {
        Some(h) => {
            let name = crate::util::from_wide_ptr_or_empty(name);
            h.find_disk_index(&name)
        }
        None => -1,
    }
}

// ----------------------------------------------------------------------
// 内存状态
// ----------------------------------------------------------------------

/// 对应原版 `GlobalMemoryStatusEx` 读取的三项结果：
/// `load`（百分比）、`used_kb`、`total_kb`。
#[no_mangle]
pub unsafe extern "C" fn tm_sys_get_memory(
    out_load: *mut u32,
    out_used_kb: *mut i32,
    out_total_kb: *mut i32,
) {
    let mut statex: MEMORYSTATUSEX = std::mem::zeroed();
    statex.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if GlobalMemoryStatusEx(&mut statex) == 0 {
        return;
    }
    if !out_load.is_null() {
        *out_load = statex.dwMemoryLoad;
    }
    if !out_used_kb.is_null() {
        *out_used_kb = ((statex.ullTotalPhys - statex.ullAvailPhys) / 1024) as i32;
    }
    if !out_total_kb.is_null() {
        *out_total_kb = (statex.ullTotalPhys / 1024) as i32;
    }
}
