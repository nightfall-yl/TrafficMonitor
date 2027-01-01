#pragma once
#include "CoreBridge.h"

// CPU 频率采集（核心逻辑由 Rust 核心库 tm_core 实现）
class CPdhCpuFreq
{
public:
    CPdhCpuFreq();
    ~CPdhCpuFreq();

    // 注意：第二次调用此函数开始才能获取到值
    bool GetCpuFreq(float& freq);

private:
    TmCpuFreq* m_handle{ nullptr };
};
