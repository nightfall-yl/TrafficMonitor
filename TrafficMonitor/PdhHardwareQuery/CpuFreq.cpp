#include "stdafx.h"
#include "CpuFreq.h"

CPdhCpuFreq::CPdhCpuFreq()
{
    m_handle = tm_sys_cpu_freq_create();
}

CPdhCpuFreq::~CPdhCpuFreq()
{
    if (m_handle != nullptr)
    {
        tm_sys_cpu_freq_destroy(m_handle);
        m_handle = nullptr;
    }
}

bool CPdhCpuFreq::GetCpuFreq(float& freq)
{
    if (m_handle == nullptr)
        return false;
    float value{};
    if (tm_sys_cpu_freq_get(m_handle, &value) != 0)
    {
        freq = value;
        return true;
    }
    return false;
}
