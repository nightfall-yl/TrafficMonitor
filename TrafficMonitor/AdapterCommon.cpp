#include "stdafx.h"
#include "AdapterCommon.h"
#include "CoreBridge.h"

#define TM_W(s) reinterpret_cast<const tm_wchar*>(s)

CAdapterCommon::CAdapterCommon()
{
}


CAdapterCommon::~CAdapterCommon()
{
}

void CAdapterCommon::GetAdapterInfo(vector<NetWorkConection>& adapters)
{
	adapters.clear();
	// 网卡枚举由 Rust 核心库（GetAdaptersInfo）完成
	const size_t count = tm_net_get_adapters(nullptr, 0);
	if (count > 0)
	{
		std::vector<TmNetAdapterC> list(count);
		tm_net_get_adapters(list.data(), count);
		for (auto& item : list)
		{
			NetWorkConection connection;
			connection.description = TmWideToAnsi(TmTakeWide(item.description));
			connection.description_2 = TmWideToAnsi(TmTakeWide(item.description_2));
			connection.ip_address = TmTakeWide(item.ip_address);
			connection.subnet_mask = TmTakeWide(item.subnet_mask);
			connection.default_gateway = TmTakeWide(item.default_gateway);
			adapters.push_back(connection);
		}
	}
	if (adapters.empty())
	{
		NetWorkConection connection{};
		connection.description = CCommon::UnicodeToStr(CCommon::LoadText(L"<", IDS_NO_CONNECTION, L">"));
		adapters.push_back(connection);
	}
}

void CAdapterCommon::RefreshIpAddress(vector<NetWorkConection>& adapters)
{
	vector<NetWorkConection> adapters_tmp;
	GetAdapterInfo(adapters_tmp);
	for (const auto& adapter_tmp : adapters_tmp)
	{
		for (auto& adapter : adapters)
		{
			if (adapter_tmp.description == adapter.description)
			{
				adapter.ip_address = adapter_tmp.ip_address;
				adapter.subnet_mask = adapter_tmp.subnet_mask;
				adapter.default_gateway = adapter_tmp.default_gateway;
			}
		}
	}
}

void CAdapterCommon::GetIfTableInfo(vector<NetWorkConection>& adapters, MIB_IFTABLE* pIfTable)
{
	// pIfTable 参数保留以兼容原有调用点；匹配逻辑由核心库读取最新的 IfTable 完成
	(void)pIfTable;
	if (adapters.empty())
		return;
	const size_t count = adapters.size();
	vector<wstring> desc_w;
	desc_w.reserve(count);
	vector<const tm_wchar*> desc_ptrs;
	desc_ptrs.reserve(count);
	for (const auto& adapter : adapters)
		desc_w.push_back(TmAnsiToWide(adapter.description));
	for (const auto& w : desc_w)
		desc_ptrs.push_back(TM_W(w.c_str()));

	vector<int32_t> indexes(count, 0);
	vector<uint32_t> in_bytes(count, 0);
	vector<uint32_t> out_bytes(count, 0);
	vector<tm_wchar*> desc2(count, nullptr);
	tm_net_match_descriptions(desc_ptrs.data(), count, indexes.data(), in_bytes.data(), out_bytes.data(), desc2.data());

	for (size_t i = 0; i < count; i++)
	{
		if (adapters[i].description.empty())
		{
			if (desc2[i] != nullptr)
				tm_string_free(desc2[i]);
			continue;
		}
		adapters[i].index = indexes[i];
		adapters[i].in_bytes = in_bytes[i];
		adapters[i].out_bytes = out_bytes[i];
		adapters[i].description_2 = (desc2[i] != nullptr) ? TmWideToAnsi(TmTakeWide(desc2[i])) : std::string();
	}
}

void CAdapterCommon::GetAllIfTableInfo(vector<NetWorkConection>& adapters, MIB_IFTABLE* pIfTable)
{
	// pIfTable 参数保留以兼容原有调用点；枚举逻辑由核心库完成
	(void)pIfTable;
	adapters.clear();
	const size_t count = tm_net_get_all_iftable(nullptr, 0);
	if (count == 0)
		return;
	std::vector<TmNetAdapterC> list(count);
	tm_net_get_all_iftable(list.data(), count);
	for (auto& item : list)
	{
		NetWorkConection connection;
		connection.description = TmWideToAnsi(TmTakeWide(item.description));
		connection.description_2 = TmWideToAnsi(TmTakeWide(item.description_2));
		connection.ip_address = TmTakeWide(item.ip_address);
		connection.subnet_mask = TmTakeWide(item.subnet_mask);
		connection.default_gateway = TmTakeWide(item.default_gateway);
		connection.index = item.index;
		connection.in_bytes = item.in_bytes;
		connection.out_bytes = item.out_bytes;
		adapters.push_back(connection);
	}
}
