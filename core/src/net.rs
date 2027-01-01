//! 网络连接枚举与网速计算（`CAdapterCommon` 与监控线程网速逻辑的 Rust 实现）。
//!
//! 与 C++ 原版一致：
//! - `GetAdapterInfo`：`GetAdaptersInfo` 枚举网卡描述、IP、掩码、网关；
//! - `GetIfTableInfo`：按描述精确匹配，失败后子串/编辑距离模糊匹配；
//! - `GetAllIfTableInfo`：列出 `MIB_IFTABLE` 所有条目并回填 IP 信息；
//! - 网速计算：相邻两次采样的字节数差除以实际时间间隔（毫秒）。

#![cfg(windows)]

use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersInfo, GetIfTable, GetNumberOfInterfaces, IP_ADAPTER_INFO, MIB_IFROW, MIB_IFTABLE,
};

use crate::util::{decode_str, encode_str, from_wide_ptr_or_empty, to_wide_leak};
use crate::TmStringList;

const ERROR_SUCCESS: u32 = 0;
const ERROR_BUFFER_OVERFLOW: u32 = 111;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

#[derive(Clone, Default)]
struct Adapter {
    /// ANSI 字节（与 C++ `std::string` 字段一一对应）
    description: Vec<u8>,
    description_2: Vec<u8>,
    ip_address: String,
    subnet_mask: String,
    default_gateway: String,
    index: i32,
    in_bytes: u32,
    out_bytes: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TmNetAdapterC {
    pub description: *mut u16,
    pub description_2: *mut u16,
    pub ip_address: *mut u16,
    pub subnet_mask: *mut u16,
    pub default_gateway: *mut u16,
    pub index: i32,
    pub in_bytes: u32,
    pub out_bytes: u32,
}

fn cstr_to_bytes(buf: &[i8]) -> Vec<u8> {
    let mut out = Vec::new();
    for &b in buf {
        if b == 0 {
            break;
        }
        out.push(b as u8);
    }
    out
}

fn u8cstr_to_bytes(buf: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for &b in buf {
        if b == 0 {
            break;
        }
        out.push(b);
    }
    out
}

fn bytes_to_wide_string(bytes: &[u8]) -> String {
    decode_str(bytes, false)
}

fn allocate_aligned(bytes: usize) -> Vec<u64> {
    let words = (bytes + 7) / 8;
    vec![0u64; words.max(1)]
}

unsafe fn read_adapters_info() -> Vec<Adapter> {
    let mut size: u32 = std::mem::size_of::<IP_ADAPTER_INFO>() as u32;
    let mut buffer = allocate_aligned(size as usize);
    let mut ret = GetAdaptersInfo(buffer.as_mut_ptr() as *mut IP_ADAPTER_INFO, &mut size);
    if ret == ERROR_BUFFER_OVERFLOW {
        buffer = allocate_aligned(size as usize);
        ret = GetAdaptersInfo(buffer.as_mut_ptr() as *mut IP_ADAPTER_INFO, &mut size);
    }
    let mut adapters = Vec::new();
    if ret != ERROR_SUCCESS {
        return adapters;
    }
    let mut current = buffer.as_ptr() as *const IP_ADAPTER_INFO;
    while !current.is_null() {
        let info = &*current;
        let mut adapter = Adapter::default();
        adapter.description = cstr_to_bytes(&info.Description);
        adapter.ip_address = bytes_to_wide_string(&cstr_to_bytes(&info.IpAddressList.IpAddress.String));
        adapter.subnet_mask = bytes_to_wide_string(&cstr_to_bytes(&info.IpAddressList.IpMask.String));
        adapter.default_gateway =
            bytes_to_wide_string(&cstr_to_bytes(&info.GatewayList.IpAddress.String));
        adapters.push(adapter);
        current = info.Next;
    }
    adapters
}

unsafe fn read_if_table() -> Option<Vec<MIB_IFROW>> {
    let mut size: u32 = 0;
    let mut ret = GetIfTable(std::ptr::null_mut(), &mut size, 0);
    if ret != ERROR_INSUFFICIENT_BUFFER && ret != ERROR_SUCCESS {
        return None;
    }
    let mut buffer = allocate_aligned(size as usize);
    ret = GetIfTable(buffer.as_mut_ptr() as *mut MIB_IFTABLE, &mut size, 0);
    if ret == ERROR_INSUFFICIENT_BUFFER {
        buffer = allocate_aligned(size as usize);
        ret = GetIfTable(buffer.as_mut_ptr() as *mut MIB_IFTABLE, &mut size, 0);
    }
    if ret != ERROR_SUCCESS {
        return None;
    }
    let table = &*(buffer.as_ptr() as *const MIB_IFTABLE);
    let count = table.dwNumEntries as usize;
    let first = table.table.as_ptr();
    let rows = std::slice::from_raw_parts(first, count.min(4096));
    Some(rows.to_vec())
}

fn similarity_ld(src: &[u8], target: &[u8]) -> f64 {
    let n = src.len();
    let m = target.len();
    if n == 0 || m == 0 {
        return 0.0;
    }
    let mut d = vec![vec![0i32; m + 1]; n + 1];
    for i in 0..=n {
        d[i][0] = i as i32;
    }
    for j in 0..=m {
        d[0][j] = j as i32;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if target[j - 1] == src[i - 1] { 0 } else { 1 };
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
        }
    }
    1.0 - (d[n][m] as f64) / (n.max(m) as f64)
}

fn find_connection_exact(connection: &[u8], rows: &[MIB_IFROW]) -> i32 {
    for (i, row) in rows.iter().enumerate() {
        let descr = u8cstr_to_bytes(&row.bDescr);
        if descr == connection {
            return i as i32;
        }
    }
    -1
}

fn find_connection_fuzzy(connection: &[u8], rows: &[MIB_IFROW]) -> i32 {
    for (i, row) in rows.iter().enumerate() {
        let descr = u8cstr_to_bytes(&row.bDescr);
        let found = if descr.len() >= connection.len() {
            if connection.is_empty() {
                true
            } else {
                descr.windows(connection.len()).any(|w| w == connection)
            }
        } else if descr.is_empty() {
            // 原版 `connection.find("")` 返回 0，视为命中
            true
        } else {
            connection.windows(descr.len()).any(|w| w == descr.as_slice())
        };
        if found {
            return i as i32;
        }
    }
    let mut max_degree = 0.0f64;
    let mut best_index = 0i32;
    for (i, row) in rows.iter().enumerate() {
        let descr = u8cstr_to_bytes(&row.bDescr);
        let degree = similarity_ld(&descr, connection);
        if degree > max_degree {
            max_degree = degree;
            best_index = i as i32;
        }
    }
    // 原版在没有任何匹配时也返回 0（best_index 初值）；保持一致
    best_index
}

/// 按 [adapter descriptions] 顺序匹配 IfTable（对应 `CAdapterCommon::GetIfTableInfo`）。
///
/// `out_index` / `out_in_bytes` / `out_out_bytes` 为长度至少 `count` 的调用方缓冲区；
/// `out_desc2` 返回每条描述对应的 IfTable 描述（本库分配的 UTF-16 字符串，用
/// `tm_string_free` 释放）。返回匹配成功条数。
#[no_mangle]
pub unsafe extern "C" fn tm_net_match_descriptions(
    descriptions: *const *const u16,
    count: usize,
    out_index: *mut i32,
    out_in_bytes: *mut u32,
    out_out_bytes: *mut u32,
    out_desc2: *mut *mut u16,
) -> usize {
    if descriptions.is_null()
        || out_index.is_null()
        || out_in_bytes.is_null()
        || out_out_bytes.is_null()
        || out_desc2.is_null()
    {
        return 0;
    }
    let rows = read_if_table().unwrap_or_default();
    let mut matched = 0usize;
    for i in 0..count {
        let desc = from_wide_ptr_or_empty(*descriptions.add(i));
        let desc_bytes = encode_str(&desc, false);
        if desc_bytes.is_empty() {
            continue;
        }
        let mut index = find_connection_exact(&desc_bytes, &rows);
        if index == -1 {
            index = find_connection_fuzzy(&desc_bytes, &rows);
        }
        if index < 0 || index as usize >= rows.len() {
            *out_index.add(i) = -1;
            *out_in_bytes.add(i) = 0;
            *out_out_bytes.add(i) = 0;
            *out_desc2.add(i) = to_wide_leak("");
        } else {
            let row = &rows[index as usize];
            *out_index.add(i) = index;
            *out_in_bytes.add(i) = row.dwInOctets;
            *out_out_bytes.add(i) = row.dwOutOctets;
            let desc2 = u8cstr_to_bytes(&row.bDescr);
            *out_desc2.add(i) = to_wide_leak(&bytes_to_wide_string(&desc2));
            matched += 1;
        }
    }
    matched
}

fn to_c_adapter(adapter: &Adapter) -> TmNetAdapterC {
    use crate::util::to_wide_leak;
    TmNetAdapterC {
        description: to_wide_leak(&bytes_to_wide_string(&adapter.description)),
        description_2: to_wide_leak(&bytes_to_wide_string(&adapter.description_2)),
        ip_address: to_wide_leak(&adapter.ip_address),
        subnet_mask: to_wide_leak(&adapter.subnet_mask),
        default_gateway: to_wide_leak(&adapter.default_gateway),
        index: adapter.index,
        in_bytes: adapter.in_bytes,
        out_bytes: adapter.out_bytes,
    }
}

unsafe fn adapter_from_c(a: &TmNetAdapterC) -> Adapter {
    let desc = from_wide_ptr_or_empty(a.description);
    let desc2 = from_wide_ptr_or_empty(a.description_2);
    Adapter {
        description: encode_str(&desc, false),
        description_2: encode_str(&desc2, false),
        ip_address: from_wide_ptr_or_empty(a.ip_address),
        subnet_mask: from_wide_ptr_or_empty(a.subnet_mask),
        default_gateway: from_wide_ptr_or_empty(a.default_gateway),
        index: a.index,
        in_bytes: a.in_bytes,
        out_bytes: a.out_bytes,
    }
}

/// 对应 `CAdapterCommon::GetAdapterInfo`。
/// 返回写入的条数；`out` 为空或容量不足时返回总条数。
#[no_mangle]
pub unsafe extern "C" fn tm_net_get_adapters(out: *mut TmNetAdapterC, cap: usize) -> usize {
    let adapters = read_adapters_info();
    if !out.is_null() && cap >= adapters.len() {
        for (i, adapter) in adapters.iter().enumerate() {
            *out.add(i) = to_c_adapter(adapter);
        }
    }
    adapters.len()
}

/// 释放适配器结构中由本库分配的字符串（不释放数组本身）。
#[no_mangle]
pub unsafe extern "C" fn tm_net_free_adapters(adapters: *mut TmNetAdapterC, count: usize) {
    if adapters.is_null() {
        return;
    }
    for i in 0..count {
        let a = &mut *adapters.add(i);
        crate::util::free_wide(a.description);
        crate::util::free_wide(a.description_2);
        crate::util::free_wide(a.ip_address);
        crate::util::free_wide(a.subnet_mask);
        crate::util::free_wide(a.default_gateway);
        a.description = std::ptr::null_mut();
        a.description_2 = std::ptr::null_mut();
        a.ip_address = std::ptr::null_mut();
        a.subnet_mask = std::ptr::null_mut();
        a.default_gateway = std::ptr::null_mut();
    }
}

/// 对应 `CAdapterCommon::GetIfTableInfo`：为每个适配器填入 IfTable 索引与字节计数。
/// 返回匹配成功的条数。
#[no_mangle]
pub unsafe extern "C" fn tm_net_refresh_iftable_info(
    adapters: *mut TmNetAdapterC,
    count: usize,
) -> usize {
    if adapters.is_null() || count == 0 {
        return 0;
    }
    let Some(rows) = read_if_table() else {
        return 0;
    };
    let mut matched = 0usize;
    for i in 0..count {
        let c_adapter = &mut *adapters.add(i);
        let mut adapter = adapter_from_c(c_adapter);
        if adapter.description.is_empty() {
            continue;
        }
        let mut index = find_connection_exact(&adapter.description, &rows);
        if index == -1 {
            index = find_connection_fuzzy(&adapter.description, &rows);
        }
        if index < 0 || index as usize >= rows.len() {
            adapter.index = -1;
            adapter.in_bytes = 0;
            adapter.out_bytes = 0;
            adapter.description_2.clear();
        } else {
            let row = &rows[index as usize];
            adapter.index = index;
            adapter.in_bytes = row.dwInOctets;
            adapter.out_bytes = row.dwOutOctets;
            adapter.description_2 = u8cstr_to_bytes(&row.bDescr);
            matched += 1;
        }
        crate::util::free_wide(c_adapter.description);
        crate::util::free_wide(c_adapter.description_2);
        c_adapter.description = crate::util::to_wide_leak(&bytes_to_wide_string(&adapter.description));
        c_adapter.description_2 =
            crate::util::to_wide_leak(&bytes_to_wide_string(&adapter.description_2));
        c_adapter.index = adapter.index;
        c_adapter.in_bytes = adapter.in_bytes;
        c_adapter.out_bytes = adapter.out_bytes;
    }
    matched
}

/// 对应 `CAdapterCommon::GetAllIfTableInfo`：列出 IfTable 中所有连接并回填 IP 信息。
#[no_mangle]
pub unsafe extern "C" fn tm_net_get_all_iftable(
    out: *mut TmNetAdapterC,
    cap: usize,
) -> usize {
    let Some(rows) = read_if_table() else {
        return 0;
    };
    let ip_adapters = read_adapters_info();
    let mut result: Vec<Adapter> = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let descr = u8cstr_to_bytes(&row.bDescr);
        let mut adapter = Adapter::default();
        adapter.description = descr.clone();
        adapter.description_2 = descr.clone();
        adapter.index = i as i32;
        adapter.in_bytes = row.dwInOctets;
        adapter.out_bytes = row.dwOutOctets;
        adapter.ip_address = "-.-.-.-".to_string();
        adapter.subnet_mask = "-.-.-.-".to_string();
        adapter.default_gateway = "-.-.-.-".to_string();
        for candidate in &ip_adapters {
            if !candidate.description.is_empty()
                && descr
                    .windows(candidate.description.len())
                    .any(|w| w == candidate.description.as_slice())
            {
                adapter.ip_address = candidate.ip_address.clone();
                adapter.subnet_mask = candidate.subnet_mask.clone();
                adapter.default_gateway = candidate.default_gateway.clone();
                break;
            }
        }
        result.push(adapter);
    }
    if !out.is_null() && cap >= result.len() {
        for (i, adapter) in result.iter().enumerate() {
            *out.add(i) = to_c_adapter(adapter);
        }
    }
    result.len()
}

/// 对应 `GetNumberOfInterfaces`。
#[no_mangle]
pub unsafe extern "C" fn tm_net_get_interface_count() -> u32 {
    let mut count: u32 = 0;
    if GetNumberOfInterfaces(&mut count) == ERROR_SUCCESS {
        count
    } else {
        0
    }
}

/// 计算单次采样的网速。
///
/// * `cur_in` / `cur_out`：本次采样的累计收发字节数；
/// * `last_in` / `last_out`：上次采样的累计字节数；
/// * `invalid_flag`：连接是否发生变化（为 1 时本次网速记为 0）；
/// * `elapsed_ms`：两次采样的时间间隔（毫秒）。
///
/// 语义与原版 `DoMonitorAcquisition` 内的计算公式一致：
/// 若本次/上次字节数均为 0、连接变化、或计数器回退，则速度记为 0；
/// 否则 `speed = (cur - last) * 1000 / elapsed_ms`。
#[no_mangle]
pub unsafe extern "C" fn tm_net_calc_speed(
    cur_in: u64,
    cur_out: u64,
    last_in: u64,
    last_out: u64,
    invalid_flag: i32,
    elapsed_ms: u32,
    out_cur_in: *mut u64,
    out_cur_out: *mut u64,
    out_in_speed: *mut u64,
    out_out_speed: *mut u64,
) {
    let invalid = (cur_in == 0 && cur_out == 0)
        || (last_in == 0 && last_out == 0)
        || invalid_flag != 0
        || last_in > cur_in
        || last_out > cur_out;
    let (cur_in_delta, cur_out_delta) = if invalid {
        (0u64, 0u64)
    } else {
        (cur_in - last_in, cur_out - last_out)
    };
    let span = elapsed_ms.max(1) as u64;
    if !out_cur_in.is_null() {
        *out_cur_in = cur_in_delta;
    }
    if !out_cur_out.is_null() {
        *out_cur_out = cur_out_delta;
    }
    if !out_in_speed.is_null() {
        *out_in_speed = cur_in_delta.wrapping_mul(1000) / span;
    }
    if !out_out_speed.is_null() {
        *out_out_speed = cur_out_delta.wrapping_mul(1000) / span;
    }
}

/// 供 FFI 侧使用的辅助：把 `TmStringList` 用于接口占位（当前未使用，保留以稳定 ABI）。
#[allow(dead_code)]
fn _list_placeholder(list: TmStringList) -> TmStringList {
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_resets_on_invalid_conditions() {
        let mut i = 0u64;
        let mut o = 0u64;
        let mut ci = 0u64;
        let mut co = 0u64;
        unsafe {
            // 首次采样（last 全 0）-> 速度为 0
            tm_net_calc_speed(1000, 2000, 0, 0, 0, 1000, &mut ci, &mut co, &mut i, &mut o);
            assert_eq!((i, o, ci, co), (0, 0, 0, 0));
            // 正常采样
            tm_net_calc_speed(3000, 5000, 1000, 2000, 0, 1000, &mut ci, &mut co, &mut i, &mut o);
            assert_eq!((i, o, ci, co), (2000, 3000, 2000, 3000));
            // 连接变化
            tm_net_calc_speed(4000, 6000, 3000, 5000, 1, 1000, &mut ci, &mut co, &mut i, &mut o);
            assert_eq!((i, o), (0, 0));
            // 计数器回退
            tm_net_calc_speed(100, 200, 3000, 5000, 0, 1000, &mut ci, &mut co, &mut i, &mut o);
            assert_eq!((i, o), (0, 0));
            // 非整秒间隔
            tm_net_calc_speed(2000, 4000, 1000, 2000, 0, 500, &mut ci, &mut co, &mut i, &mut o);
            assert_eq!((i, o), (2000, 4000));
        }
    }

    #[test]
    fn similarity_bounds() {
        assert_eq!(similarity_ld(b"", b"abc"), 0.0);
        assert_eq!(similarity_ld(b"abc", b"abc"), 1.0);
        assert!(similarity_ld(b"Intel(R) Ethernet", b"Intel Ethernet") > 0.7);
    }
}
