Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include nsDialogs.nsh
!include x64.nsh
!include WinVer.nsh
!include Win\COM.nsh
Var previousDir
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
!define MUI_WELCOMEPAGE_TEXT "为当前 Windows 用户安装，无需管理员权限。$\r$\n$\r$\n安装和更新均保留主机簿、凭据和偏好。首次安装会直接使用便携版保存的默认配置。$\r$\n$\r$\n请先退出正在运行的 PX Shell。$\r$\n$\r$\n下一步可以选择安装位置。"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowDesktopOption
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ReadDesktopOption
!insertmacro MUI_PAGE_WELCOME
!define MUI_DIRECTORYPAGE_TEXT_TOP "选择程序的安装文件夹，也可以直接输入路径。更换目录会移除旧位置的程序文件，主机簿和偏好保持不变。请选择当前用户可写的独立文件夹。"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ValidateDestination
!insertmacro MUI_PAGE_DIRECTORY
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
    ReadRegStr $previousDir HKCU "${KEY}" "InstallLocation"
    ${If} $previousDir != ""
        GetFullPathName $previousDir "$previousDir"
        ${If} $INSTDIR == "$LOCALAPPDATA\Programs\PX Shell"
            StrCpy $INSTDIR $previousDir
        ${EndIf}
    ${EndIf}
FunctionEnd

Function ValidateDestination
    ; NSIS GetFullPathName requires an existing path. A new install may
    ; need to create the entire directory hierarchy.
    System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR", i ${NSIS_MAX_STRLEN}, w .r1, p 0)i.r0'
    System::Call 'shlwapi::PathIsRootW(w r1)i.r2'
    ${If} $0 < 4
    ${OrIf} $0 > 220
    ${OrIf} $2 != 0
        MessageBox MB_ICONEXCLAMATION "请选择磁盘下的独立文件夹，路径长度不能超过 220 个字符。" /SD IDOK
        Abort
    ${EndIf}
    StrCpy $INSTDIR $1
    ${If} $INSTDIR != $previousDir
        ${If} ${FileExists} "$INSTDIR\px-shell.exe"
        ${OrIf} ${FileExists} "$INSTDIR\Uninstall.exe"
        ${OrIf} ${FileExists} "$INSTDIR\QUICKSTART.md"
        ${OrIf} ${FileExists} "$INSTDIR\THIRD-PARTY-NOTICES.txt"
            MessageBox MB_ICONEXCLAMATION "此处已有同名文件。请选择其他文件夹，以免覆盖已有程序或文档。" /SD IDOK
            Abort
        ${EndIf}
    ${EndIf}
    ClearErrors
    CreateDirectory "$INSTDIR"
    GetTempFileName $0 "$INSTDIR"
    ${If} ${Errors}
        MessageBox MB_ICONEXCLAMATION "无法写入该文件夹，请选择当前用户有写入权限的位置。" /SD IDOK
        Abort
    ${EndIf}
    Delete "$0"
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

!macro CheckClosed dir
    retry:
    IfFileExists "${dir}\px-shell.exe" 0 ready
    ClearErrors
    FileOpen $0 "${dir}\px-shell.exe" a
    IfErrors 0 closefile
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "请退出 PX Shell 后重试。" /SD IDCANCEL IDRETRY retry
    Abort
    closefile:
    FileClose $0
    ready:
!macroend

Section
    SetShellVarContext current
    IfSilent 0 +2
    Call ValidateDestination
    ${If} $previousDir != ""
        !insertmacro CheckClosed "$previousDir"
    ${EndIf}
    SetOutPath "$INSTDIR"
    SetOverwrite on
    File "..\dist\px-shell.exe"
    File "..\dist\QUICKSTART.md"
    File "..\dist\THIRD-PARTY-NOTICES.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortCut "$SMPROGRAMS\PX Shell.lnk" "$INSTDIR\px-shell.exe"
    !insertmacro ReadDesktopTarget
    ${If} $previousDir != ""
    ${AndIf} $previousDir != $INSTDIR
    ${AndIf} $desktopTarget == "$previousDir\px-shell.exe"
        Delete "${DESKTOP_LINK}"
    ${EndIf}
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
    ${If} $previousDir != ""
    ${AndIf} $previousDir != $INSTDIR
    ${AndIf} ${FileExists} "$previousDir\Uninstall.exe"
    ${AndIf} ${FileExists} "$previousDir\px-shell.exe"
        ; Avoid removing the new files if two paths refer to the same folder.
        GetFullPathName /SHORT $0 "$previousDir"
        GetFullPathName /SHORT $1 "$INSTDIR"
        ${If} $0 != $1
            Delete "$previousDir\px-shell.exe"
            Delete "$previousDir\QUICKSTART.md"
            Delete "$previousDir\THIRD-PARTY-NOTICES.txt"
            Delete "$previousDir\Uninstall.exe"
            RMDir "$previousDir"
        ${EndIf}
    ${EndIf}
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
    !insertmacro CheckClosed "$INSTDIR"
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
