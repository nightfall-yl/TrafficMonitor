#pragma once
#include "CommonData.h"
#include "CoreBridge.h"

// 历史流量文件读写。核心逻辑由 Rust 核心库（tm_core）实现，
// 本类保留原有接口与内存镜像，界面/统计代码无需改动。
class CHistoryTrafficFile
{
public:
	CHistoryTrafficFile(const wstring& file_path);
	~CHistoryTrafficFile();

	CHistoryTrafficFile(const CHistoryTrafficFile&) = delete;
	CHistoryTrafficFile& operator=(const CHistoryTrafficFile&) = delete;

	void Save() const;
	void SaveTodayOnly() const;	// 仅更新第一行（lines计数）和今天的记录（第二行），用于频繁保存时减少I/O
	void Load();
	void LoadSize();			//仅读取文件的大小
	void Merge(const CHistoryTrafficFile& history_traffic, bool ignore_same_data = false);		//合并另一个CHistoryTrafficFile对象。如果ignore_same_data为true，则忽略相同日期的项，否则将相同日期的流量数据相加
	void OnDateChanged();		//日期改变时调用，将今天的记录移到历史记录，创建新的今天的记录

	const wstring& GetFilePath() const { return m_file_path; }
	const void SetFilePath(const wstring& file_path);

	// 获取完整流量列表（用于统计功能）
	deque<HistoryTraffic>& GetTraffics() { if (m_cache_dirty) UpdateCache(); return m_traffics_cache; }
	const deque<HistoryTraffic>& GetTraffics() const { if (m_cache_dirty) UpdateCache(); return m_traffics_cache; }

	// 获取今天的记录（第一条）
	HistoryTraffic& GetTodayTraffic() { return m_today_traffic; }
	const HistoryTraffic& GetTodayTraffic() const { return m_today_traffic; }

	// 获取历史记录链表
	const list<HistoryTraffic>& GetHistoryTraffics() const { return m_history_traffics; }

	__int64 GetTodayUpTraffic() const { return m_today_up_traffic; }
	__int64 GetTodayDownTraffic() const { return m_today_down_traffic; }
	size_t Size() const { return m_size; }

	// 写入今天的记录（替代对外部引用 `GetTodayTraffic().up_kBytes = ...` 的直接修改）
	void SetTodayTrafficKb(unsigned __int64 up_kbytes, unsigned __int64 down_kbytes);

private:
	void UpdateCache() const;	//更新缓存（用于统计功能）
	void SyncFromHandle();		//从核心库句柄同步内存镜像

private:
	wstring m_file_path;
	HistoryTraffic m_today_traffic{};
	list<HistoryTraffic> m_history_traffics;
	mutable deque<HistoryTraffic> m_traffics_cache;
	mutable bool m_cache_dirty{ true };
	__int64 m_today_up_traffic{};
	__int64 m_today_down_traffic{};
	size_t m_size{};
	TmHistoryFile* m_handle{ nullptr };
};
