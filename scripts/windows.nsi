Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include nsDialogs.nsh
!include x64.nsh
!include WinVer.nsh
!include Win\COM.nsh
Var desktopChoice
Var desktopBox
Var desktopTarget
!define DESKTOP_LINK "$DESKTOP\PX Shell.lnk"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PXShell"
!define PROFILE "$APPDATA\PX Shell"
!define CACHE "$LOCALAPPDATA\PX Shell\updates"
Name "PX Shell"
OutFile "..\dist\PX-Shell-v${VERSION}-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\PX Shell"
BrandingText "PX Shell   /   ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "PX Shell"
VIAddVersionKey "FileDescription" "PX Shell 安装与更新"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "PX Shell contributors"
!define MUI_ICON "..\assets\px.ico"
!define MUI_UNICON "..\assets\px.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\dist\wizard.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "..\dist\wizard.bmp"
!define MUI_WELCOMEPAGE_TITLE "安装或更新 PX Shell  v${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "为当前 Windows 用户安装，无需管理员权限。$\r$\n$\r$\n安装和更新均保留主机簿、凭据和偏好。首次安装会直接使用便携版保存的默认配置。$\r$\n$\r$\n请先退出正在运行的 PX Shell。$\r$\n$\r$\n安装位置$\r$\n$INSTDIR"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowDesktopOption
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ReadDesktopOption
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\px-shell.exe"
!insertmacro MUI_PAGE_FINISH
UninstPage custom un.DataPage un.ReadChoice
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
    ${IfNot} ${RunningX64}
    ${OrIfNot} ${AtLeastWin10}
        MessageBox MB_ICONSTOP "需要 Windows 10 或 11 x64。"
        Abort
    ${EndIf}
    SetRegView 64
    ReadRegDWORD $desktopChoice HKCU "${KEY}" "DesktopShortcut"
    ${If} ${Errors}
        StrCpy $desktopChoice ${BST_CHECKED}
    ${EndIf}
    ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
    ${If} $0 != ""
        StrCpy $INSTDIR "$0"
    ${EndIf}
FunctionEnd

Function ShowDesktopOption
    ${NSD_CreateCheckBox} 120u 176u 195u 14u "创建桌面快捷方式"
    Pop $desktopBox
    SetCtlColors $desktopBox "${MUI_TEXTCOLOR}" "${MUI_BGCOLOR}"
    ${NSD_SetState} $desktopBox $desktopChoice
FunctionEnd

Function ReadDesktopOption
    ${NSD_GetState} $desktopBox $desktopChoice
FunctionEnd

; A renamed or repointed shortcut belongs to the user. Never delete it
; just because it has the name that setup normally uses.
!macro ReadDesktopTarget
    StrCpy $desktopTarget ""
    ${If} ${FileExists} "${DESKTOP_LINK}"
        !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
        ${If} $0 P<> 0
            ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
            ${If} $1 P<> 0
                ${IPersistFile::Load} $1 '("${DESKTOP_LINK}",0).r2'
                ${If} $2 = 0
                    ${IShellLink::GetPath} $0 '(.r3,${NSIS_MAX_STRLEN},0,0).r2'
                    ${If} $2 = 0
                        StrCpy $desktopTarget $3
                    ${EndIf}
                ${EndIf}
                ${IUnknown::Release} $1 ""
            ${EndIf}
            ${IUnknown::Release} $0 ""
        ${EndIf}
    ${EndIf}
!macroend

!macro CheckClosed
    retry:
    IfFileExists "$INSTDIR\px-shell.exe" 0 ready
    ClearErrors
    FileOpen $0 "$INSTDIR\px-shell.exe" a
    IfErrors 0 closefile
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "请退出 PX Shell 后重试。" /SD IDCANCEL IDRETRY retry
    Abort
    closefile:
    FileClose $0
    ready:
!macroend

Section
    SetShellVarContext current
    !insertmacro CheckClosed
    SetOutPath "$INSTDIR"
    SetOverwrite on
    File "..\dist\px-shell.exe"
    File "..\dist\QUICKSTART.md"
    File "..\dist\THIRD-PARTY-NOTICES.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortCut "$SMPROGRAMS\PX Shell.lnk" "$INSTDIR\px-shell.exe"
    !insertmacro ReadDesktopTarget
    ${If} $desktopChoice == ${BST_CHECKED}
        ${IfNot} ${FileExists} "${DESKTOP_LINK}"
            ClearErrors
            CreateShortCut "${DESKTOP_LINK}" "$INSTDIR\px-shell.exe" "" "$INSTDIR\px-shell.exe" 0
            ${If} ${Errors}
                MessageBox MB_ICONEXCLAMATION "无法创建桌面快捷方式。你仍可以通过开始菜单打开 PX Shell。" /SD IDOK
            ${EndIf}
        ${ElseIf} $desktopTarget != "$INSTDIR\px-shell.exe"
            MessageBox MB_ICONINFORMATION "桌面有同名快捷方式，已保留原文件。可从开始菜单打开 PX Shell。" /SD IDOK
        ${EndIf}
    ${ElseIf} $desktopTarget == "$INSTDIR\px-shell.exe"
        Delete "${DESKTOP_LINK}"
    ${EndIf}
    WriteRegDWORD HKCU "${KEY}" "DesktopShortcut" $desktopChoice
    WriteRegStr HKCU "${KEY}" "DisplayName" "PX Shell"
    WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${KEY}" "Publisher" "PX Shell"
    WriteRegStr HKCU "${KEY}" "URLInfoAbout" "https://github.com/TiChuXiXi/px-shell"
    WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\px-shell.exe"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Var purge
Var choice
Function un.DataPage
    !insertmacro MUI_HEADER_TEXT "卸载 PX Shell" "请先退出所有 PX Shell 窗口。"
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 4u 100% 28u "将删除程序、桌面和开始菜单快捷方式以及下载的更新包。默认保留主机簿，以便下次安装时继续使用。"
    Pop $0
    ${NSD_CreateCheckBox} 0 42u 100% 16u "同时清除当前用户的主机簿和偏好设置"
    Pop $choice
    ${NSD_CreateLabel} 0 66u 100% 74u "勾选后将永久清除默认配置中的主机、已保存的凭据、快捷命令和信任记录。便携版也使用此配置。$\r$\n$\r$\n${PROFILE}\book.json$\r$\n$\r$\n外部私钥、已下载的文件和自定义配置目录会保留。"
    Pop $0
    nsDialogs::Show
FunctionEnd
Function un.ReadChoice
    ${NSD_GetState} $choice $purge
FunctionEnd

Section "Uninstall"
    SetShellVarContext current
    SetRegView 64
    !insertmacro CheckClosed
    !insertmacro ReadDesktopTarget
    Delete "$INSTDIR\px-shell.exe"
    IfFileExists "$INSTDIR\px-shell.exe" 0 +2
    Abort "程序仍在使用中。"
    Delete "$INSTDIR\QUICKSTART.md"
    Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
    ${If} $desktopTarget == "$INSTDIR\px-shell.exe"
        Delete "${DESKTOP_LINK}"
    ${EndIf}
    Delete "$SMPROGRAMS\PX Shell.lnk"
    DeleteRegKey HKCU "${KEY}"
    Delete "${CACHE}\PX-Shell-Setup.exe"
    RMDir "${CACHE}"
    RMDir "$LOCALAPPDATA\PX Shell"
    ${If} $purge == ${BST_CHECKED}
        Delete "${PROFILE}\book.json"
        Delete "${PROFILE}\book.*.tmp"
        RMDir "${PROFILE}"
        IfFileExists "${PROFILE}\book.json" 0 +2
        MessageBox MB_ICONEXCLAMATION "无法删除主机簿，请检查文件权限。"
    ${EndIf}
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
