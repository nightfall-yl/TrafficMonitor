// CoreBridge.h
// Rust 核心库（tm_core.dll）的 C ABI 声明与少量 C++ 辅助函数。
// C++ 侧的界面/绘制/插件宿主代码保持不变，核心逻辑通过本头文件调用 tm_core。
#pragma once

#ifndef TM_CORE_BRIDGE_H
#define TM_CORE_BRIDGE_H

#include <cstdint>
#include <cstddef>
#include <string>

typedef unsigned short tm_wchar;

struct TmHistoryFile;
struct TmIni;
struct TmSkin;
struct TmCpuUsage;
struct TmCpuFreq;
struct TmGpuUsage;
struct TmDiskUsage;

#pragma pack(push, 8)
typedef struct TmStringList
{
    tm_wchar** items;
    size_t count;
} TmStringList;

typedef struct TmHistoryRecord
{
    int32_t year;
    int32_t month;
    int32_t day;
    uint64_t up_kbytes;
    uint64_t down_kbytes;
    uint8_t mixed;
} TmHistoryRecord;

typedef struct TmNetAdapterC
{
    tm_wchar* description;
    tm_wchar* description_2;
    tm_wchar* ip_address;
    tm_wchar* subnet_mask;
    tm_wchar* default_gateway;
    int32_t index;
    uint32_t in_bytes;
    uint32_t out_bytes;
} TmNetAdapterC;

typedef struct TmSkinItemC
{
    tm_wchar* node;
    int32_t x;
    int32_t y;
    int32_t width;
    int32_t align;
    int32_t show;
} TmSkinItemC;
#pragma pack(pop)

extern "C" {

// ---------------- 通用 ----------------
void tm_string_free(tm_wchar* ptr);
void tm_string_list_free(TmStringList* list);
int32_t tm_core_version(void);

// ---------------- 历史流量 ----------------
TmHistoryFile* tm_history_create(const tm_wchar* path);
void tm_history_destroy(TmHistoryFile* handle);
void tm_history_set_path(TmHistoryFile* handle, const tm_wchar* path);
void tm_history_load(TmHistoryFile* handle);
void tm_history_load_size(TmHistoryFile* handle);
void tm_history_save(const TmHistoryFile* handle);
void tm_history_save_today_only(const TmHistoryFile* handle);
void tm_history_merge(TmHistoryFile* dst, const TmHistoryFile* src, int32_t ignore_same_data);
void tm_history_on_date_changed(TmHistoryFile* handle);
int32_t tm_history_get_today(TmHistoryFile* handle, TmHistoryRecord* out);
void tm_history_set_today_kbytes(TmHistoryFile* handle, uint64_t up_kbytes, uint64_t down_kbytes);
size_t tm_history_get_traffics(TmHistoryFile* handle, TmHistoryRecord* out, size_t cap);
size_t tm_history_get_history(const TmHistoryFile* handle, TmHistoryRecord* out, size_t cap);
int64_t tm_history_get_today_up_traffic(const TmHistoryFile* handle);
int64_t tm_history_get_today_down_traffic(const TmHistoryFile* handle);
size_t tm_history_size(const TmHistoryFile* handle);

// ---------------- INI ----------------
TmIni* tm_ini_create_from_file(const tm_wchar* path, int32_t force_utf8);
TmIni* tm_ini_create_empty(void);
TmIni* tm_ini_create_from_text(const tm_wchar* text);
void tm_ini_destroy(TmIni* handle);
void tm_ini_set_file_path(TmIni* handle, const tm_wchar* path);
void tm_ini_set_save_as_utf8(TmIni* handle, int32_t utf8);
int32_t tm_ini_save(const TmIni* handle);
void tm_ini_write_string(TmIni* handle, const tm_wchar* app, const tm_wchar* key, const tm_wchar* value);
tm_wchar* tm_ini_get_string(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, const tm_wchar* default_value);
int32_t tm_ini_try_get_string(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, const tm_wchar* default_value, tm_wchar** out_value);
void tm_ini_write_raw(TmIni* handle, const tm_wchar* app, const tm_wchar* key, const tm_wchar* value);
int32_t tm_ini_get_raw(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, tm_wchar** out_value);
void tm_ini_write_int(TmIni* handle, const tm_wchar* app, const tm_wchar* key, int32_t value);
int32_t tm_ini_get_int(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, int32_t default_value);
void tm_ini_write_bool(TmIni* handle, const tm_wchar* app, const tm_wchar* key, int32_t value);
int32_t tm_ini_get_bool(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, int32_t default_value);
void tm_ini_write_int_array(TmIni* handle, const tm_wchar* app, const tm_wchar* key, const int32_t* values, int32_t size);
void tm_ini_get_int_array(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, int32_t* values, int32_t size, int32_t default_value);
void tm_ini_write_bool_array(TmIni* handle, const tm_wchar* app, const tm_wchar* key, const uint8_t* values, int32_t size);
void tm_ini_get_bool_array(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, uint8_t* values, int32_t size, int32_t default_value);
void tm_ini_write_string_list(TmIni* handle, const tm_wchar* app, const tm_wchar* key, const tm_wchar* const* items, int32_t count);
void tm_ini_get_string_list(const TmIni* handle, const tm_wchar* app, const tm_wchar* key, const tm_wchar* const* default_items, int32_t default_count, TmStringList* out);
void tm_ini_get_all_app_name(const TmIni* handle, const tm_wchar* prefix, TmStringList* out);
void tm_ini_get_all_key_values(const TmIni* handle, const tm_wchar* app, TmStringList* out_keys, TmStringList* out_values);
int32_t tm_ini_remove_section(TmIni* handle, const tm_wchar* app);

// ---------------- 皮肤 XML 解析 ----------------
TmSkin* tm_skin_parse_xml(const tm_wchar* path);
void tm_skin_destroy(TmSkin* handle);
int32_t tm_skin_text_color_count(const TmSkin* handle);
uint32_t tm_skin_text_color_at(const TmSkin* handle, int32_t index);
int32_t tm_skin_get_specify_each_item_color(const TmSkin* handle);
tm_wchar* tm_skin_get_skin_author(const TmSkin* handle);
tm_wchar* tm_skin_get_font_name(const TmSkin* handle);
int32_t tm_skin_get_font_size(const TmSkin* handle);
int32_t tm_skin_get_font_style(const TmSkin* handle);
int32_t tm_skin_get_text_height(const TmSkin* handle);
int32_t tm_skin_get_no_label(const TmSkin* handle);
int32_t tm_skin_get_display_text_count(const TmSkin* handle);
void tm_skin_get_display_text(const TmSkin* handle, int32_t index, tm_wchar** out_node, tm_wchar** out_text);
int32_t tm_skin_get_plugin_map_count(const TmSkin* handle);
void tm_skin_get_plugin_map(const TmSkin* handle, int32_t index, tm_wchar** out_node, tm_wchar** out_plugin_id);
int32_t tm_skin_get_layout_info(const TmSkin* handle, int32_t which, int32_t* out_width, int32_t* out_height);
void tm_skin_get_layout_item(const TmSkin* handle, int32_t which, int32_t index, TmSkinItemC* out);
void tm_skin_get_preview(const TmSkin* handle, int32_t* out_width, int32_t* out_height, int32_t* out_lx, int32_t* out_ly, int32_t* out_sx, int32_t* out_sy);

// ---------------- 网络采集 ----------------
size_t tm_net_get_adapters(TmNetAdapterC* out, size_t cap);
void tm_net_free_adapters(TmNetAdapterC* adapters, size_t count);
size_t tm_net_refresh_iftable_info(TmNetAdapterC* adapters, size_t count);
size_t tm_net_get_all_iftable(TmNetAdapterC* out, size_t cap);
size_t tm_net_match_descriptions(const tm_wchar* const* descriptions, size_t count, int32_t* out_index, uint32_t* out_in_bytes, uint32_t* out_out_bytes, tm_wchar** out_desc2);
uint32_t tm_net_get_interface_count(void);
void tm_net_calc_speed(uint64_t cur_in, uint64_t cur_out, uint64_t last_in, uint64_t last_out, int32_t invalid_flag, uint32_t elapsed_ms, uint64_t* out_cur_in, uint64_t* out_cur_out, uint64_t* out_in_speed, uint64_t* out_out_speed);

// ---------------- 系统信息采集 ----------------
TmCpuUsage* tm_sys_cpu_usage_create(int32_t win_major_version);
void tm_sys_cpu_usage_destroy(TmCpuUsage* handle);
int32_t tm_sys_cpu_usage_get(TmCpuUsage* handle, int32_t use_cpu_time);
TmCpuFreq* tm_sys_cpu_freq_create(void);
void tm_sys_cpu_freq_destroy(TmCpuFreq* handle);
int32_t tm_sys_cpu_freq_get(TmCpuFreq* handle, float* out_freq);
TmGpuUsage* tm_sys_gpu_usage_create(void);
void tm_sys_gpu_usage_destroy(TmGpuUsage* handle);
int32_t tm_sys_gpu_usage_get(TmGpuUsage* handle, int32_t* out_usage);
TmDiskUsage* tm_sys_disk_usage_create(void);
void tm_sys_disk_usage_destroy(TmDiskUsage* handle);
int32_t tm_sys_disk_usage_get(TmDiskUsage* handle, int32_t disk_index, int32_t* out_usage);
int32_t tm_sys_disk_usage_disk_count(const TmDiskUsage* handle);
int32_t tm_sys_disk_usage_is_available(const TmDiskUsage* handle);
tm_wchar* tm_sys_disk_usage_disk_name(const TmDiskUsage* handle, int32_t index);
int32_t tm_sys_disk_usage_find_index(const TmDiskUsage* handle, const tm_wchar* name);
void tm_sys_get_memory(uint32_t* out_load, int32_t* out_used_kb, int32_t* out_total_kb);

} // extern "C"

// ---------------- C++ 辅助 ----------------
// 接管 Rust 返回的宽字符串并释放
std::wstring TmTakeWide(tm_wchar* ptr);
// UTF-8 <-> UTF-16 转换（不依赖 theApp 初始化）
std::string TmWideToUtf8(const std::wstring& s);
std::wstring TmUtf8ToWide(const std::string& s);
// 与 CCommon 的 ANSI(CP_ACP) 转换一致
std::string TmWideToAnsi(const std::wstring& s);
std::wstring TmAnsiToWide(const std::string& s);

#endif // TM_CORE_BRIDGE_H
