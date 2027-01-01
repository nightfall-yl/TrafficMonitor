#pragma once
#include "CoreBridge.h"

// GPU 利用率监控类（核心逻辑由 Rust 核心库 tm_core 实现）
class CPdhGPUUsage
{
public:
    CPdhGPUUsage();
    ~CPdhGPUUsage();

    // 获取GPU利用率（0-100）
    // 返回值: true=成功, false=失败
    // 注意：首次调用通常返回false（PDH需要预热），建议间隔200ms以上再次调用
    bool GetGpuUsage(/*out*/ int& usage);

private:
    TmGpuUsage* m_handle{ nullptr };
};
