#include "stdafx.h"
#include "DiskUsage.h"

CPdhDiskUsage::CPdhDiskUsage()
{
    m_handle = tm_sys_disk_usage_create();
    if (m_handle != nullptr)
    {
        m_isAvailable = tm_sys_disk_usage_is_available(m_handle) != 0;
        int count = tm_sys_disk_usage_disk_count(m_handle);
        for (int i = 0; i < count; i++)
        {
            tm_wchar* name_ptr = tm_sys_disk_usage_disk_name(m_handle, i);
            std::wstring name = TmTakeWide(name_ptr);
            m_diskNames.push_back(CString(name.c_str()));
        }
    }
}

CPdhDiskUsage::~CPdhDiskUsage()
{
    if (m_handle != nullptr)
    {
        tm_sys_disk_usage_destroy(m_handle);
        m_handle = nullptr;
    }
}

bool CPdhDiskUsage::GetDiskUsage(int diskIndex, int& usage)
{
    if (m_handle == nullptr)
        return false;
    int value{};
    if (tm_sys_disk_usage_get(m_handle, diskIndex, &value) != 0)
    {
        usage = value;
        return true;
    }
    return false;
}

int CPdhDiskUsage::FindDiskIndex(const std::wstring diskName)
{
    if (m_handle != nullptr)
        return tm_sys_disk_usage_find_index(m_handle, reinterpret_cast<const tm_wchar*>(diskName.c_str()));
    return -1;
}
