#include "stdafx.h"
#include "GpuUsage.h"

CPdhGPUUsage::CPdhGPUUsage()
{
    m_handle = tm_sys_gpu_usage_create();
}

CPdhGPUUsage::~CPdhGPUUsage()
{
    if (m_handle != nullptr)
    {
        tm_sys_gpu_usage_destroy(m_handle);
        m_handle = nullptr;
    }
}

bool CPdhGPUUsage::GetGpuUsage(int& usage)
{
    if (m_handle == nullptr)
        return false;
    int value{};
    if (tm_sys_gpu_usage_get(m_handle, &value) != 0)
    {
        usage = value;
        return true;
    }
    return false;
}
