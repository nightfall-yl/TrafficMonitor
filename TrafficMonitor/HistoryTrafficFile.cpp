?#include "stdafx.h"
#include "HistoryTrafficFile.h"

#define TM_W(s) reinterpret_cast<const tm_wchar*>(s)

static HistoryTraffic HistoryFromRecord(const TmHistoryRecord& r)
{
	HistoryTraffic h;
	h.year = r.year;
	h.month = r.month;
	h.day = r.day;
	h.up_kBytes = r.up_kbytes;
	h.down_kBytes = r.down_kbytes;
	h.mixed = r.mixed != 0;
	return h;
}

CHistoryTrafficFile::CHistoryTrafficFile(const wstring& file_path)
	: m_file_path(file_path)
{
	m_handle = tm_history_create(TM_W(file_path.c_str()));
}

CHistoryTrafficFile::~CHistoryTrafficFile()
{
	if (m_handle != nullptr)
	{
		tm_history_destroy(m_handle);
		m_handle = nullptr;
	}
}

const void CHistoryTrafficFile::SetFilePath(const wstring& file_path)
{
	m_file_path = file_path;
	if (m_handle != nullptr)
		tm_history_set_path(m_handle, TM_W(file_path.c_str()));
}

void CHistoryTrafficFile::SyncFromHandle()
{
	if (m_handle == nullptr)
		return;

	TmHistoryRecord rec{};
	if (tm_history_get_today(m_handle, &rec) != 0)
		m_today_traffic = HistoryFromRecord(rec);

	const size_t history_count = tm_history_get_history(m_handle, nullptr, 0);
	m_history_traffics.clear();
	if (history_count > 0)
	{
		std::vector<TmHistoryRecord> records(history_count);
		tm_history_get_history(m_handle, records.data(), history_count);
		for (const auto& item : records)
			m_history_traffics.push_back(HistoryFromRecord(item));
	}

	m_today_up_traffic = tm_history_get_today_up_traffic(m_handle);
	m_today_down_traffic = tm_history_get_today_down_traffic(m_handle);
	m_size = tm_history_size(m_handle);
	m_cache_dirty = true;
}

void CHistoryTrafficFile::UpdateCache() const
{
	m_traffics_cache.clear();
	m_traffics_cache.push_front(m_today_traffic);
	m_traffics_cache.insert(m_traffics_cache.end(), m_history_traffics.begin(), m_history_traffics.end());
	m_cache_dirty = false;
}

void CHistoryTrafficFile::Save() const
{
	if (m_handle == nullptr)
		return;
	// 确保镜像中今天的记录已写回核心库
	tm_history_set_today_kbytes(m_handle, m_today_traffic.up_kBytes, m_today_traffic.down_kBytes);
	tm_history_save(m_handle);
}

void CHistoryTrafficFile::SaveTodayOnly() const
{
	if (m_handle == nullptr)
		return;
	tm_history_set_today_kbytes(m_handle, m_today_traffic.up_kBytes, m_today_traffic.down_kBytes);
	tm_history_save_today_only(m_handle);
}

void CHistoryTrafficFile::Load()
{
	if (m_handle == nullptr)
		return;
	tm_history_load(m_handle);
	SyncFromHandle();
}

void CHistoryTrafficFile::LoadSize()
{
	if (m_handle == nullptr)
		return;
	tm_history_load_size(m_handle);
	m_size = tm_history_size(m_handle);
}

void CHistoryTrafficFile::Merge(const CHistoryTrafficFile& history_traffic, bool ignore_same_data)
{
	if (m_handle == nullptr || history_traffic.m_handle == nullptr)
		return;
	tm_history_merge(m_handle, history_traffic.m_handle, ignore_same_data ? 1 : 0);
	SyncFromHandle();
}

void CHistoryTrafficFile::OnDateChanged()
{
	if (m_handle == nullptr)
		return;
	tm_history_on_date_changed(m_handle);
	SyncFromHandle();
}

void CHistoryTrafficFile::SetTodayTrafficKb(unsigned __int64 up_kbytes, unsigned __int64 down_kbytes)
{
	m_today_traffic.up_kBytes = up_kbytes;
	m_today_traffic.down_kBytes = down_kbytes;
	if (m_handle != nullptr)
		tm_history_set_today_kbytes(m_handle, up_kbytes, down_kbytes);
	m_cache_dirty = true;
}
