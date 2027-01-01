#include "stdafx.h"
#include "IniHelper.h"
#include "Common.h"

#define TM_W(s) reinterpret_cast<const tm_wchar*>(s)

CIniHelper::CIniHelper(const wstring& file_path, bool force_utf8)
{
    m_file_path = file_path;
    m_handle = tm_ini_create_from_file(TM_W(file_path.c_str()), force_utf8 ? 1 : 0);
    if (m_handle == nullptr)
        m_handle = tm_ini_create_empty();
}

CIniHelper::CIniHelper(UINT id, bool is_utf8)
{
    m_ini_str = CCommon::GetTextResource(id, is_utf8 ? 1 : 0).GetString();
    m_handle = tm_ini_create_from_text(TM_W(m_ini_str.c_str()));
}

CIniHelper::CIniHelper()
{
    m_handle = tm_ini_create_empty();
}


CIniHelper::~CIniHelper()
{
    if (m_handle != nullptr)
    {
        tm_ini_destroy(m_handle);
        m_handle = nullptr;
    }
}

void CIniHelper::FromDirectString(const wstring& str_content)
{
    m_ini_str = str_content;
    if (m_handle != nullptr)
        tm_ini_destroy(m_handle);
    m_handle = tm_ini_create_from_text(TM_W(str_content.c_str()));
}

void CIniHelper::SetSaveAsUTF8(bool utf8)
{
    m_save_as_utf8 = utf8;
    if (m_handle != nullptr)
        tm_ini_set_save_as_utf8(m_handle, utf8 ? 1 : 0);
}

void CIniHelper::WriteString(const wchar_t * AppName, const wchar_t * KeyName, const wstring& str)
{
    if (m_handle != nullptr)
        tm_ini_write_string(m_handle, TM_W(AppName), TM_W(KeyName), TM_W(str.c_str()));
}

wstring CIniHelper::GetString(const wchar_t * AppName, const wchar_t * KeyName, const wchar_t* default_str) const
{
    if (m_handle == nullptr)
        return wstring{ default_str };
    tm_wchar* out = nullptr;
    out = tm_ini_get_string(m_handle, TM_W(AppName), TM_W(KeyName), TM_W(default_str));
    return TmTakeWide(out);
}

bool CIniHelper::GetString(const wchar_t* AppName, const wchar_t* KeyName, wstring& str) const
{
    if (m_handle == nullptr)
        return false;
    tm_wchar* out = nullptr;
    int found = tm_ini_try_get_string(m_handle, TM_W(AppName), TM_W(KeyName), TM_W(str.c_str()), &out);
    if (out != nullptr)
        str = TmTakeWide(out);
    return found != 0;
}

void CIniHelper::WriteInt(const wchar_t * AppName, const wchar_t * KeyName, int value)
{
    if (m_handle != nullptr)
        tm_ini_write_int(m_handle, TM_W(AppName), TM_W(KeyName), value);
}

int CIniHelper::GetInt(const wchar_t * AppName, const wchar_t * KeyName, int default_value) const
{
    if (m_handle == nullptr)
        return default_value;
    return tm_ini_get_int(m_handle, TM_W(AppName), TM_W(KeyName), default_value);
}

void CIniHelper::WriteBool(const wchar_t * AppName, const wchar_t * KeyName, bool value)
{
    if (m_handle != nullptr)
        tm_ini_write_bool(m_handle, TM_W(AppName), TM_W(KeyName), value ? 1 : 0);
}

bool CIniHelper::GetBool(const wchar_t * AppName, const wchar_t * KeyName, bool default_value) const
{
    if (m_handle == nullptr)
        return default_value;
    return tm_ini_get_bool(m_handle, TM_W(AppName), TM_W(KeyName), default_value ? 1 : 0) != 0;
}

void CIniHelper::WriteIntArray(const wchar_t * AppName, const wchar_t * KeyName, const int * values, int size)
{
    if (m_handle != nullptr)
        tm_ini_write_int_array(m_handle, TM_W(AppName), TM_W(KeyName), values, size);
}

void CIniHelper::GetIntArray(const wchar_t * AppName, const wchar_t * KeyName, int * values, int size, int default_value) const
{
    if (m_handle != nullptr)
        tm_ini_get_int_array(m_handle, TM_W(AppName), TM_W(KeyName), values, size, default_value);
}

void CIniHelper::WriteBoolArray(const wchar_t * AppName, const wchar_t * KeyName, const bool * values, int size)
{
    if (m_handle == nullptr)
        return;
    vector<uint8_t> bytes(static_cast<size_t>(size > 0 ? size : 0));
    for (int i = 0; i < size; i++)
        bytes[i] = values[i] ? 1 : 0;
    tm_ini_write_bool_array(m_handle, TM_W(AppName), TM_W(KeyName), bytes.data(), size);
}

void CIniHelper::GetBoolArray(const wchar_t * AppName, const wchar_t * KeyName, bool * values, int size, bool default_value) const
{
    if (m_handle == nullptr || values == nullptr || size <= 0)
        return;
    vector<uint8_t> bytes(static_cast<size_t>(size), default_value ? 1 : 0);
    tm_ini_get_bool_array(m_handle, TM_W(AppName), TM_W(KeyName), bytes.data(), size, default_value ? 1 : 0);
    for (int i = 0; i < size; i++)
        values[i] = bytes[i] != 0;
}

void CIniHelper::WriteStringList(const wchar_t* AppName, const wchar_t* KeyName, const vector<wstring>& values)
{
    if (m_handle == nullptr)
        return;
    vector<const tm_wchar*> items;
    items.reserve(values.size());
    for (const auto& value : values)
        items.push_back(TM_W(value.c_str()));
    tm_ini_write_string_list(m_handle, TM_W(AppName), TM_W(KeyName), items.empty() ? nullptr : items.data(), static_cast<int>(values.size()));
}

void CIniHelper::GetStringList(const wchar_t* AppName, const wchar_t* KeyName, vector<wstring>& values, const vector<wstring>& default_value) const
{
    values.clear();
    if (m_handle == nullptr)
    {
        values = default_value;
        return;
    }
    vector<const tm_wchar*> defaults;
    defaults.reserve(default_value.size());
    for (const auto& value : default_value)
        defaults.push_back(TM_W(value.c_str()));
    TmStringList out{};
    tm_ini_get_string_list(m_handle, TM_W(AppName), TM_W(KeyName), defaults.empty() ? nullptr : defaults.data(), static_cast<int>(default_value.size()), &out);
    for (size_t i = 0; i < out.count; i++)
        values.push_back(wstring(reinterpret_cast<const wchar_t*>(out.items[i])));
    tm_string_list_free(&out);
}

vector<wstring> CIniHelper::GetAllAppName(const wstring& prefix) const
{
    vector<wstring> list;
    if (m_handle == nullptr)
        return list;
    TmStringList out{};
    tm_ini_get_all_app_name(m_handle, TM_W(prefix.c_str()), &out);
    for (size_t i = 0; i < out.count; i++)
        list.push_back(wstring(reinterpret_cast<const wchar_t*>(out.items[i])));
    tm_string_list_free(&out);
    return list;
}

void CIniHelper::GetAllKeyValues(const wstring& AppName, std::map<wstring, wstring>& map) const
{
    if (m_handle == nullptr)
        return;
    TmStringList keys{};
    TmStringList values{};
    tm_ini_get_all_key_values(m_handle, TM_W(AppName.c_str()), &keys, &values);
    size_t count = keys.count < values.count ? keys.count : values.count;
    for (size_t i = 0; i < count; i++)
    {
        wstring key(reinterpret_cast<const wchar_t*>(keys.items[i]));
        wstring value(reinterpret_cast<const wchar_t*>(values.items[i]));
        map[key] = value;
    }
    tm_string_list_free(&keys);
    tm_string_list_free(&values);
}

bool CIniHelper::RemoveSection(const wstring& AppName)
{
    if (m_handle == nullptr)
        return false;
    return tm_ini_remove_section(m_handle, TM_W(AppName.c_str())) != 0;
}

bool CIniHelper::Save()
{
    if (m_handle == nullptr || m_file_path.empty())
        return false;
    return tm_ini_save(m_handle) != 0;
}

void CIniHelper::_WriteString(const wchar_t * AppName, const wchar_t * KeyName, const wstring & str)
{
    if (m_handle != nullptr)
        tm_ini_write_raw(m_handle, TM_W(AppName), TM_W(KeyName), TM_W(str.c_str()));
}

bool CIniHelper::_GetString(const wchar_t* AppName, const wchar_t* KeyName, wstring& str) const
{
    if (m_handle == nullptr)
        return false;
    tm_wchar* out = nullptr;
    int found = tm_ini_get_raw(m_handle, TM_W(AppName), TM_W(KeyName), &out);
    if (found != 0 && out != nullptr)
        str = TmTakeWide(out);
    else if (out != nullptr)
        tm_string_free(out);
    return found != 0;
}
