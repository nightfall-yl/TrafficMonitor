#include "stdafx.h"
#include "CoreBridge.h"

#pragma comment(lib, "tm_core.lib")

std::wstring TmTakeWide(tm_wchar* ptr)
{
    if (ptr == nullptr)
        return std::wstring();
    std::wstring result(reinterpret_cast<const wchar_t*>(ptr));
    tm_string_free(ptr);
    return result;
}

static std::string TmWideToCodePage(const std::wstring& s, UINT code_page)
{
    if (s.empty())
        return std::string();
    int size = WideCharToMultiByte(code_page, 0, s.c_str(), static_cast<int>(s.size()), nullptr, 0, nullptr, nullptr);
    if (size <= 0)
        return std::string();
    std::string out(static_cast<size_t>(size), '\0');
    WideCharToMultiByte(code_page, 0, s.c_str(), static_cast<int>(s.size()), &out[0], size, nullptr, nullptr);
    return out;
}

static std::wstring TmCodePageToWide(const std::string& s, UINT code_page)
{
    if (s.empty())
        return std::wstring();
    int size = MultiByteToWideChar(code_page, 0, s.c_str(), static_cast<int>(s.size()), nullptr, 0);
    if (size <= 0)
        return std::wstring();
    std::wstring out(static_cast<size_t>(size), L'\0');
    MultiByteToWideChar(code_page, 0, s.c_str(), static_cast<int>(s.size()), &out[0], size);
    return out;
}

std::string TmWideToUtf8(const std::wstring& s)
{
    return TmWideToCodePage(s, CP_UTF8);
}

std::wstring TmUtf8ToWide(const std::string& s)
{
    return TmCodePageToWide(s, CP_UTF8);
}

std::string TmWideToAnsi(const std::wstring& s)
{
    return TmWideToCodePage(s, CP_ACP);
}

std::wstring TmAnsiToWide(const std::string& s)
{
    return TmCodePageToWide(s, CP_ACP);
}
