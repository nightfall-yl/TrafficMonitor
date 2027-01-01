//! TrafficMonitor Rust 核心库（`tm_core.dll`）。
//!
//! 本库通过 C ABI 为 MFC 界面壳提供核心逻辑：
//! - `history`：历史流量文件读写、合并、日期切换、统计缓存；
//! - `ini`：INI 配置读写；
//! - `net`：网络连接枚举与网速采样；
//! - `sysinfo`：CPU/内存/GPU/磁盘利用率采集；
//! - `skin`：皮肤（XML/INI）解析。
//!
//! 所有导出函数均为 `extern "C"`，字符串统一使用以 0 结尾的 UTF-16（`wchar_t`）。

pub mod history;
pub mod ini;
pub mod skin;

#[cfg(windows)]
pub mod net;
#[cfg(windows)]
pub mod sysinfo;

mod util;

use std::ffi::c_void;

use util::{free_wide, from_wide_ptr_or_empty, to_wide_leak};

// ======================================================================
// 通用字符串工具
// ======================================================================

/// 释放本库返回的 UTF-16 字符串。
#[no_mangle]
pub unsafe extern "C" fn tm_string_free(ptr: *mut u16) {
    free_wide(ptr);
}

/// 字符串列表（供返回 `vector<wstring>` 的接口使用）。
#[repr(C)]
pub struct TmStringList {
    pub items: *mut *mut u16,
    pub count: usize,
}

impl TmStringList {
    fn from_vec(values: Vec<String>) -> Self {
        let mut ptrs: Vec<*mut u16> = values.iter().map(|s| to_wide_leak(s)).collect();
        ptrs.shrink_to_fit();
        let count = ptrs.len();
        let ptr = ptrs.as_mut_ptr();
        std::mem::forget(ptrs);
        Self { items: ptr, count }
    }

    fn empty() -> Self {
        Self {
            items: std::ptr::null_mut(),
            count: 0,
        }
    }
}

/// 释放字符串列表。
#[no_mangle]
pub unsafe extern "C" fn tm_string_list_free(list: *mut TmStringList) {
    if list.is_null() {
        return;
    }
    let list = &mut *list;
    if !list.items.is_null() {
        let slice = std::slice::from_raw_parts_mut(list.items, list.count);
        for item in slice.iter() {
            free_wide(*item);
        }
        // 回收指针数组本身
        let boxed = Box::from_raw(std::ptr::slice_from_raw_parts_mut(list.items, list.count));
        drop(boxed);
    }
    list.items = std::ptr::null_mut();
    list.count = 0;
}

// ======================================================================
// 历史流量
// ======================================================================

pub struct TmHistoryFile {
    inner: history::HistoryTrafficFile,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TmHistoryRecord {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub up_kbytes: u64,
    pub down_kbytes: u64,
    pub mixed: u8,
}

impl From<&history::HistoryTraffic> for TmHistoryRecord {
    fn from(t: &history::HistoryTraffic) -> Self {
        Self {
            year: t.year,
            month: t.month,
            day: t.day,
            up_kbytes: t.up_kbytes,
            down_kbytes: t.down_kbytes,
            mixed: if t.mixed { 1 } else { 0 },
        }
    }
}

impl From<&TmHistoryRecord> for history::HistoryTraffic {
    fn from(t: &TmHistoryRecord) -> Self {
        Self {
            year: t.year,
            month: t.month,
            day: t.day,
            up_kbytes: t.up_kbytes,
            down_kbytes: t.down_kbytes,
            mixed: t.mixed != 0,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_create(path: *const u16) -> *mut TmHistoryFile {
    let path = from_wide_ptr_or_empty(path);
    let inner = history::HistoryTrafficFile::new(&path);
    Box::into_raw(Box::new(TmHistoryFile { inner }))
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_destroy(handle: *mut TmHistoryFile) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_set_path(handle: *mut TmHistoryFile, path: *const u16) {
    if let Some(h) = handle.as_mut() {
        h.inner.file_path = from_wide_ptr_or_empty(path);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_load(handle: *mut TmHistoryFile) {
    if let Some(h) = handle.as_mut() {
        h.inner.load();
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_load_size(handle: *mut TmHistoryFile) {
    if let Some(h) = handle.as_mut() {
        h.inner.load_size();
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_save(handle: *const TmHistoryFile) {
    if let Some(h) = handle.as_ref() {
        h.inner.save();
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_save_today_only(handle: *const TmHistoryFile) {
    if let Some(h) = handle.as_ref() {
        h.inner.save_today_only();
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_merge(
    dst: *mut TmHistoryFile,
    src: *const TmHistoryFile,
    ignore_same_data: i32,
) {
    if dst.is_null() || src.is_null() {
        return;
    }
    let dst_ref = &mut *dst;
    let src_ref = &*src;
    // 避免同一句柄自合并时产生借用冲突
    if dst == src as *mut TmHistoryFile {
        let clone = src_ref.inner.clone();
        dst_ref.inner.merge(&clone, ignore_same_data != 0);
    } else {
        dst_ref.inner.merge(&src_ref.inner, ignore_same_data != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_on_date_changed(handle: *mut TmHistoryFile) {
    if let Some(h) = handle.as_mut() {
        h.inner.on_date_changed();
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_get_today(
    handle: *mut TmHistoryFile,
    out: *mut TmHistoryRecord,
) -> i32 {
    if handle.is_null() || out.is_null() {
        return 0;
    }
    let h = &mut *handle;
    *out = TmHistoryRecord::from(&h.inner.today_traffic);
    1
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_set_today_kbytes(
    handle: *mut TmHistoryFile,
    up_kbytes: u64,
    down_kbytes: u64,
) {
    if let Some(h) = handle.as_mut() {
        h.inner.set_today_kbytes(up_kbytes, down_kbytes);
    }
}

/// 获取合并后的完整列表（今天的记录在前）。返回总条数；`out` 为空或 `cap` 不足时
/// 只返回总条数，不写入（调用方先查询数量再分配缓冲区）。
#[no_mangle]
pub unsafe extern "C" fn tm_history_get_traffics(
    handle: *mut TmHistoryFile,
    out: *mut TmHistoryRecord,
    cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let h = &mut *handle;
    let items: Vec<history::HistoryTraffic> = h.inner.traffics().to_vec();
    if !out.is_null() && cap >= items.len() {
        for (i, item) in items.iter().enumerate() {
            *out.add(i) = TmHistoryRecord::from(item);
        }
    }
    items.len()
}

/// 获取历史记录列表（不含今天的记录），按日期从大到小。
#[no_mangle]
pub unsafe extern "C" fn tm_history_get_history(
    handle: *const TmHistoryFile,
    out: *mut TmHistoryRecord,
    cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let h = &*handle;
    let items = &h.inner.history_traffics;
    if !out.is_null() && cap >= items.len() {
        for (i, item) in items.iter().enumerate() {
            *out.add(i) = TmHistoryRecord::from(item);
        }
    }
    items.len()
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_get_today_up_traffic(handle: *const TmHistoryFile) -> i64 {
    handle.as_ref().map(|h| h.inner.today_up_traffic).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_get_today_down_traffic(handle: *const TmHistoryFile) -> i64 {
    handle
        .as_ref()
        .map(|h| h.inner.today_down_traffic)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_history_size(handle: *const TmHistoryFile) -> usize {
    handle.as_ref().map(|h| h.inner.size).unwrap_or(0)
}

// ======================================================================
// INI
// ======================================================================

pub struct TmIni {
    inner: ini::IniFile,
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_create_from_file(
    path: *const u16,
    force_utf8: i32,
) -> *mut TmIni {
    let path = from_wide_ptr_or_empty(path);
    let inner = ini::IniFile::from_file(&path, force_utf8 != 0);
    Box::into_raw(Box::new(TmIni { inner }))
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_create_empty() -> *mut TmIni {
    Box::into_raw(Box::new(TmIni {
        inner: ini::IniFile::default(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_create_from_text(text: *const u16) -> *mut TmIni {
    let text = from_wide_ptr_or_empty(text);
    Box::into_raw(Box::new(TmIni {
        inner: ini::IniFile::from_content(&text),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_destroy(handle: *mut TmIni) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_set_file_path(handle: *mut TmIni, path: *const u16) {
    if let Some(h) = handle.as_mut() {
        h.inner.set_file_path(&from_wide_ptr_or_empty(path));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_set_save_as_utf8(handle: *mut TmIni, utf8: i32) {
    if let Some(h) = handle.as_mut() {
        h.inner.set_save_as_utf8(utf8 != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_save(handle: *const TmIni) -> i32 {
    handle.as_ref().map(|h| h.inner.save() as i32).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_string(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    value: *const u16,
) {
    if let Some(h) = handle.as_mut() {
        h.inner.write_string(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            &from_wide_ptr_or_empty(value),
        );
    }
}

/// 返回新分配的 UTF-16 字符串（调用方用 `tm_string_free` 释放）。
#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_string(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    default_value: *const u16,
) -> *mut u16 {
    match handle.as_ref() {
        Some(h) => {
            let value = h.inner.get_string(
                &from_wide_ptr_or_empty(app),
                &from_wide_ptr_or_empty(key),
                &from_wide_ptr_or_empty(default_value),
            );
            to_wide_leak(&value)
        }
        None => to_wide_leak(""),
    }
}

/// 返回是否成功读到键（`out` 返回实际字符串，需要调用方传入缓冲区语义由调用方处理）。
/// 这里为简化：返回 1 表示找到，并通过 `out_value` 返回新分配的 UTF-16 字符串。
#[no_mangle]
pub unsafe extern "C" fn tm_ini_try_get_string(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    default_value: *const u16,
    out_value: *mut *mut u16,
) -> i32 {
    match handle.as_ref() {
        Some(h) => {
            let (found, value) = h.inner.try_get_string(
                &from_wide_ptr_or_empty(app),
                &from_wide_ptr_or_empty(key),
                &from_wide_ptr_or_empty(default_value),
            );
            if !out_value.is_null() {
                *out_value = to_wide_leak(&value);
            }
            found as i32
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_int(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    value: i32,
) {
    if let Some(h) = handle.as_mut() {
        h.inner
            .write_int(&from_wide_ptr_or_empty(app), &from_wide_ptr_or_empty(key), value);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_int(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    default_value: i32,
) -> i32 {
    match handle.as_ref() {
        Some(h) => h.inner.get_int(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            default_value,
        ),
        None => default_value,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_bool(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    value: i32,
) {
    if let Some(h) = handle.as_mut() {
        h.inner
            .write_bool(&from_wide_ptr_or_empty(app), &from_wide_ptr_or_empty(key), value != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_bool(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    default_value: i32,
) -> i32 {
    match handle.as_ref() {
        Some(h) => h.inner.get_bool(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            default_value != 0,
        ) as i32,
        None => default_value,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_int_array(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    values: *const i32,
    size: i32,
) {
    if let Some(h) = handle.as_mut() {
        if size <= 0 || values.is_null() {
            h.inner
                .write_int_array(&from_wide_ptr_or_empty(app), &from_wide_ptr_or_empty(key), &[]);
            return;
        }
        let slice = std::slice::from_raw_parts(values, size as usize);
        h.inner
            .write_int_array(&from_wide_ptr_or_empty(app), &from_wide_ptr_or_empty(key), slice);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_int_array(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    values: *mut i32,
    size: i32,
    default_value: i32,
) {
    if let Some(h) = handle.as_ref() {
        if values.is_null() || size <= 0 {
            return;
        }
        let result = h.inner.get_int_array(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            size as usize,
            default_value,
        );
        for (i, v) in result.iter().enumerate() {
            *values.add(i) = *v;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_bool_array(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    values: *const u8,
    size: i32,
) {
    if let Some(h) = handle.as_mut() {
        let slice: Vec<bool> = if values.is_null() || size <= 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(values, size as usize)
                .iter()
                .map(|v| *v != 0)
                .collect()
        };
        h.inner
            .write_bool_array(&from_wide_ptr_or_empty(app), &from_wide_ptr_or_empty(key), &slice);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_bool_array(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    values: *mut u8,
    size: i32,
    default_value: i32,
) {
    let _ = default_value;
    if let Some(h) = handle.as_ref() {
        if values.is_null() || size <= 0 {
            return;
        }
        let result = h.inner.get_bool_array(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            size as usize,
        );
        for (i, v) in result.iter().enumerate() {
            *values.add(i) = if *v { 1 } else { 0 };
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_string_list(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    items: *const *const u16,
    count: i32,
) {
    if let Some(h) = handle.as_mut() {
        let list: Vec<String> = if items.is_null() || count <= 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .map(|p| from_wide_ptr_or_empty(*p))
                .collect()
        };
        h.inner.write_string_list(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            &list,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_string_list(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    default_items: *const *const u16,
    default_count: i32,
    out: *mut TmStringList,
) {
    if out.is_null() {
        return;
    }
    let defaults: Vec<String> = if default_items.is_null() || default_count <= 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(default_items, default_count as usize)
            .iter()
            .map(|p| from_wide_ptr_or_empty(*p))
            .collect()
    };
    match handle.as_ref() {
        Some(h) => {
            let list = h.inner.get_string_list(
                &from_wide_ptr_or_empty(app),
                &from_wide_ptr_or_empty(key),
                &defaults,
            );
            *out = TmStringList::from_vec(list);
        }
        None => *out = TmStringList::from_vec(defaults),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_all_app_name(
    handle: *const TmIni,
    prefix: *const u16,
    out: *mut TmStringList,
) {
    if out.is_null() {
        return;
    }
    match handle.as_ref() {
        Some(h) => {
            let list = h
                .inner
                .get_all_app_name(&from_wide_ptr_or_empty(prefix));
            *out = TmStringList::from_vec(list);
        }
        None => *out = TmStringList::empty(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_all_key_values(
    handle: *const TmIni,
    app: *const u16,
    out_keys: *mut TmStringList,
    out_values: *mut TmStringList,
) {
    if out_keys.is_null() || out_values.is_null() {
        return;
    }
    match handle.as_ref() {
        Some(h) => {
            let pairs = h.inner.get_all_key_values(&from_wide_ptr_or_empty(app));
            let keys: Vec<String> = pairs.iter().map(|(k, _)| k.clone()).collect();
            let values: Vec<String> = pairs.iter().map(|(_, v)| v.clone()).collect();
            *out_keys = TmStringList::from_vec(keys);
            *out_values = TmStringList::from_vec(values);
        }
        None => {
            *out_keys = TmStringList::empty();
            *out_values = TmStringList::empty();
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_remove_section(
    handle: *mut TmIni,
    app: *const u16,
) -> i32 {
    match handle.as_mut() {
        Some(h) => h.inner.remove_section(&from_wide_ptr_or_empty(app)) as i32,
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_ini_write_raw(
    handle: *mut TmIni,
    app: *const u16,
    key: *const u16,
    value: *const u16,
) {
    if let Some(h) = handle.as_mut() {
        h.inner.write_raw_public(
            &from_wide_ptr_or_empty(app),
            &from_wide_ptr_or_empty(key),
            &from_wide_ptr_or_empty(value),
        );
    }
}

/// 读取原始值（不剥离引号/`$`）。返回 1 表示找到，并通过 `out_value` 返回新分配的字符串。
#[no_mangle]
pub unsafe extern "C" fn tm_ini_get_raw(
    handle: *const TmIni,
    app: *const u16,
    key: *const u16,
    out_value: *mut *mut u16,
) -> i32 {
    if out_value.is_null() {
        return 0;
    }
    match handle.as_ref() {
        Some(h) => match h
            .inner
            .get_raw_public(&from_wide_ptr_or_empty(app), &from_wide_ptr_or_empty(key))
        {
            Some(value) => {
                *out_value = to_wide_leak(&value);
                1
            }
            None => {
                *out_value = std::ptr::null_mut();
                0
            }
        },
        None => {
            *out_value = std::ptr::null_mut();
            0
        }
    }
}

/// 占位导出：保证即使未使用 `c_void` 导入也不产生告警。
#[no_mangle]
pub extern "C" fn tm_core_version() -> i32 {
    18603
}

#[allow(dead_code)]
fn _assert_c_void_used(_: *mut c_void) {}

// ======================================================================
// 皮肤 XML 解析
// ======================================================================

pub struct TmSkin {
    inner: skin::SkinData,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TmSkinItemC {
    pub node: *mut u16,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub align: i32,
    pub show: i32,
}

/// 解析指定 `skin.xml` 文件；失败返回 null。
///
/// 先按 UTF-8 严格解码；若不是合法 UTF-8（例如 ANSI/GBK 保存的第三方皮肤），
/// 退回按系统 ANSI 代码页解码，与 C++ 版 tinyxml2 直接按原始字节解析的兼容性保持一致。
#[no_mangle]
pub unsafe extern "C" fn tm_skin_parse_xml(path: *const u16) -> *mut TmSkin {
    let path = from_wide_ptr_or_empty(path);
    let Ok(bytes) = std::fs::read(&path) else {
        return std::ptr::null_mut();
    };
    let content = match std::str::from_utf8(&bytes) {
        Ok(text) => text.to_string(),
        Err(_) => {
            let body = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                &bytes[3..]
            } else {
                &bytes[..]
            };
            crate::util::decode_str(body, false)
        }
    };
    match skin::parse_skin_xml(&content) {
        Some(data) => Box::into_raw(Box::new(TmSkin { inner: data })),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_destroy(handle: *mut TmSkin) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_text_color_count(handle: *const TmSkin) -> i32 {
    handle
        .as_ref()
        .map(|h| h.inner.text_color.len() as i32)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_text_color_at(handle: *const TmSkin, index: i32) -> u32 {
    match handle.as_ref() {
        Some(h) if index >= 0 && (index as usize) < h.inner.text_color.len() => {
            h.inner.text_color[index as usize]
        }
        _ => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_specify_each_item_color(handle: *const TmSkin) -> i32 {
    handle
        .as_ref()
        .map(|h| h.inner.specify_each_item_color as i32)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_skin_author(handle: *const TmSkin) -> *mut u16 {
    handle
        .as_ref()
        .map(|h| to_wide_leak(&h.inner.skin_author))
        .unwrap_or_else(|| to_wide_leak(""))
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_font_name(handle: *const TmSkin) -> *mut u16 {
    handle
        .as_ref()
        .map(|h| to_wide_leak(&h.inner.font_name))
        .unwrap_or_else(|| to_wide_leak(""))
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_font_size(handle: *const TmSkin) -> i32 {
    handle.as_ref().map(|h| h.inner.font_size).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_font_style(handle: *const TmSkin) -> i32 {
    handle.as_ref().map(|h| h.inner.font_style).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_text_height(handle: *const TmSkin) -> i32 {
    handle.as_ref().map(|h| h.inner.text_height).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_no_label(handle: *const TmSkin) -> i32 {
    handle
        .as_ref()
        .map(|h| h.inner.no_label as i32)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_display_text_count(handle: *const TmSkin) -> i32 {
    handle
        .as_ref()
        .map(|h| h.inner.display_texts.len() as i32)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_display_text(
    handle: *const TmSkin,
    index: i32,
    out_node: *mut *mut u16,
    out_text: *mut *mut u16,
) {
    if out_node.is_null() || out_text.is_null() {
        return;
    }
    match handle.as_ref() {
        Some(h) if index >= 0 && (index as usize) < h.inner.display_texts.len() => {
            let (node, text) = &h.inner.display_texts[index as usize];
            *out_node = to_wide_leak(node);
            *out_text = to_wide_leak(text);
        }
        _ => {
            *out_node = to_wide_leak("");
            *out_text = to_wide_leak("");
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_plugin_map_count(handle: *const TmSkin) -> i32 {
    handle
        .as_ref()
        .map(|h| h.inner.plugin_map.len() as i32)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_plugin_map(
    handle: *const TmSkin,
    index: i32,
    out_node: *mut *mut u16,
    out_plugin_id: *mut *mut u16,
) {
    if out_node.is_null() || out_plugin_id.is_null() {
        return;
    }
    match handle.as_ref() {
        Some(h) if index >= 0 && (index as usize) < h.inner.plugin_map.len() => {
            let (node, id) = &h.inner.plugin_map[index as usize];
            *out_node = to_wide_leak(node);
            *out_plugin_id = to_wide_leak(id);
        }
        _ => {
            *out_node = to_wide_leak("");
            *out_plugin_id = to_wide_leak("");
        }
    }
}

fn layout_of(data: &skin::SkinData, which: i32) -> &skin::SkinLayout {
    if which == 0 {
        &data.layout_l
    } else {
        &data.layout_s
    }
}

/// 获取布局尺寸并返回布局项数量（`which`: 0 = layout_l, 1 = layout_s）。
#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_layout_info(
    handle: *const TmSkin,
    which: i32,
    out_width: *mut i32,
    out_height: *mut i32,
) -> i32 {
    match handle.as_ref() {
        Some(h) => {
            let layout = layout_of(&h.inner, which);
            if !out_width.is_null() {
                *out_width = layout.width;
            }
            if !out_height.is_null() {
                *out_height = layout.height;
            }
            layout.items.len() as i32
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_layout_item(
    handle: *const TmSkin,
    which: i32,
    index: i32,
    out: *mut TmSkinItemC,
) {
    if out.is_null() {
        return;
    }
    match handle.as_ref() {
        Some(h) => {
            let layout = layout_of(&h.inner, which);
            if index >= 0 && (index as usize) < layout.items.len() {
                let item = &layout.items[index as usize];
                *out = TmSkinItemC {
                    node: to_wide_leak(&item.node),
                    x: item.x,
                    y: item.y,
                    width: item.width,
                    align: item.align,
                    show: if item.show { 1 } else { 0 },
                };
                return;
            }
        }
        None => {}
    }
    *out = TmSkinItemC {
        node: to_wide_leak(""),
        x: 0,
        y: 0,
        width: 0,
        align: 0,
        show: 0,
    };
}

#[no_mangle]
pub unsafe extern "C" fn tm_skin_get_preview(
    handle: *const TmSkin,
    out_width: *mut i32,
    out_height: *mut i32,
    out_lx: *mut i32,
    out_ly: *mut i32,
    out_sx: *mut i32,
    out_sy: *mut i32,
) {
    let Some(h) = handle.as_ref() else {
        return;
    };
    let d = &h.inner;
    if !out_width.is_null() {
        *out_width = d.preview_width;
    }
    if !out_height.is_null() {
        *out_height = d.preview_height;
    }
    if !out_lx.is_null() {
        *out_lx = d.preview_l.0;
    }
    if !out_ly.is_null() {
        *out_ly = d.preview_l.1;
    }
    if !out_sx.is_null() {
        *out_sx = d.preview_s.0;
    }
    if !out_sy.is_null() {
        *out_sy = d.preview_s.1;
    }
}
