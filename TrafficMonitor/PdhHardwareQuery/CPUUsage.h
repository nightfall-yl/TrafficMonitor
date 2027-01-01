#pragma once
#include "CoreBridge.h"

// CPU 利用率采集（核心逻辑由 Rust 核心库 tm_core 实现）
class CCPUUsage
{
public:
    CCPUUsage();
    ~CCPUUsage();

    int GetCpuUsage(bool use_cpu_time);

private:
    TmCpuUsage* m_handle{ nullptr };
};
