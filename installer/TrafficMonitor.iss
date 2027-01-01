; TrafficMonitor Inno Setup script
; 安装目标：Program Files\TrafficMonitor（x64 标准版安装包；x86 / ARM64EC 以绿色 zip 形式随 Release 发布）
; 构建前提：已执行
;   cargo build --release --target x86_64-pc-windows-msvc   （core/ 目录）
;   msbuild TrafficMonitor.sln -p:configuration=Release -p:platform=x64
;   并将 tm_core.dll / tm_core.lib 复制到 Bin\x64\Release

#define MyAppName "TrafficMonitor"
#define MyAppVersion "1.86.3"
#define MyAppPublisher "zhongyang219"
#define MyAppURL "https://github.com/nightfall-yl/TrafficMonitor"
#define MyAppExeName "TrafficMonitor.exe"
#define BuildDir "..\Bin\x64\Release"

[Setup]
AppId={{6D3C2A9E-4F1B-4C7A-9A2D-1B7E5C8F0A31}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
VersionInfoVersion=1.86.3.0
VersionInfoProductVersion={#MyAppVersion}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableDirPage=no
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=Output
OutputBaseFilename=TrafficMonitor_Setup_{#MyAppVersion}_x64
SetupIconFile=..\TrafficMonitor\res\TrafficMonitor.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} {#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
MinVersion=10.0
; 升级安装时保留 AppData 中的配置文件与历史流量数据

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "ChineseSimplified.isl"

[CustomMessages]
english.CreateDesktopIcon=Create a &desktop shortcut
english.AdditionalIcons=Additional icons:
chinesesimplified.CreateDesktopIcon=创建桌面快捷方式(&D)
chinesesimplified.AdditionalIcons=附加快捷方式：

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BuildDir}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BuildDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
; 自带皮肤（xml_test 仅用于皮肤解析测试，不随安装包分发）
Source: "..\TrafficMonitor\skins\*"; DestDir: "{app}\skins"; Excludes: "xml_test\*"; Flags: ignoreversion recursesubdirs createallsubdirs
; 多语言界面文件：程序从 <exe目录>\language 加载
Source: "..\TrafficMonitor\language\*"; DestDir: "{app}\language"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
; postinstall 条目默认按启动 Setup 前的“原始用户”（未提权）身份运行；
; TrafficMonitor.exe 的清单要求管理员权限（UACExecutionLevel=RequireAdministrator），
; 以普通权限 CreateProcess 会报 740（请求的操作需要提升），故必须加 runascurrentuser 继承安装程序的管理员令牌
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent runascurrentuser

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  // 安装/升级前强制结束正在运行的 TrafficMonitor（未运行时返回非 0，忽略即可）
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM TrafficMonitor.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;

procedure RemoveAutoStartEntries();
var
  ResultCode: Integer;
  TaskName: String;
begin
  // 开机自启动（注册表方式）：HKCU\Software\Microsoft\Windows\CurrentVersion\Run 下值名 TrafficMonitor
  RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'TrafficMonitor');
  // 开机自启动（任务计划方式）：任务名 "Autorun for <用户名>"，见 auto_start_helper.cpp
  TaskName := 'Autorun for ' + ExpandConstant('{%USERNAME}');
  Exec(ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN "' + TaskName + '" /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    // 清理开机自启动残留项，避免卸载后登录时尝试启动已删除的 exe
    RemoveAutoStartEntries();

    // 卸载时询问是否删除配置和历史流量数据（默认不删除）
    DataDir := ExpandConstant('{userappdata}\TrafficMonitor');
    if DirExists(DataDir) then
    begin
      if MsgBox('是否同时删除 TrafficMonitor 的配置文件和历史流量数据？' + #13#10 +
                DataDir + #13#10 +
                '选择“否”将保留这些数据，以便以后重新安装时继续使用。',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
