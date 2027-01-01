#pragma once
#include "CoreBridge.h"
#include <vector>
#include <string>

// 物理磁盘利用率监控类（核心逻辑由 Rust 核心库 tm_core 实现）
class CPdhDiskUsage
{
public:
    CPdhDiskUsage();
    ~CPdhDiskUsage();

    // 获取指定物理磁盘的利用率（0-100）
    // diskIndex: 0=第一个物理磁盘, 1=第二个...
    // 返回值: true=成功, false=失败（首次调用通常失败，需间隔200ms+重试）
    bool GetDiskUsage(int diskIndex, /*out*/ int& usage);

    // 获取物理磁盘名称列表
    const std::vector<CString>& GetDiskNames() const { return m_diskNames; }

    //根据名称查找一个硬盘的序号
    int FindDiskIndex(const std::wstring diskName);

    // 检查磁盘监控是否可用
    bool IsAvailable() const { return m_isAvailable; }

private:
    TmDiskUsage* m_handle{ nullptr };
    bool m_isAvailable{ false };
    std::vector<CString> m_diskNames;  // 磁盘名称列表，按PDH返回顺序
};
