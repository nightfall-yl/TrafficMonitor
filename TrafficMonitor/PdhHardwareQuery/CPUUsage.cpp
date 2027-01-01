#include "stdafx.h"
#include "CPUUsage.h"
#include "Common.h"
#include "TrafficMonitor.h"

CCPUUsage::CCPUUsage()
{
    m_handle = tm_sys_cpu_usage_create(theApp.m_win_version.GetMajorVersion());
}

CCPUUsage::~CCPUUsage()
{
    if (m_handle != nullptr)
    {
        tm_sys_cpu_usage_destroy(m_handle);
        m_handle = nullptr;
    }
}

int CCPUUsage::GetCpuUsage(bool use_cpu_time)
{
    if (m_handle == nullptr)
        return 0;
    return tm_sys_cpu_usage_get(m_handle, use_cpu_time ? 1 : 0);
}
