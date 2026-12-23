; TakeNote installer. Per-user, no administrator rights.
;   makensis -DVERSION=2.0.0 -DBIN=<folder with TakeNote.exe> -DOUT=<setup.exe> [-DNATIVE] build/installer.nsi
; NATIVE: the build in native/, which needs no WebView2.
;
; It uses the same install folder, registry keys and command line as the 1.x installer, so it updates
; an existing TakeNote in place: `/S` silent, `--updated` started by the app, `--force-run` start TakeNote at the end.
Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include WinVer.nsh
!include x64.nsh
!include Win\COM.nsh
!include Win\Propkey.nsh

!define APP "TakeNote"
!define EXE "TakeNote.exe"
!define APP_ID "com.omarchereef.takenote"
; uuid v5 of the app id, the key TakeNote 1.x was registered under
!define GUID "d45e23c2-9159-5053-8891-04b7f2d2e587"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${GUID}"
!define UNINST_EXE "Uninstall TakeNote.exe"
!define WEBVIEW2_CLIENT "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\TakeNote"
InstallDirRegKey HKCU "Software\${GUID}" "InstallLocation"
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${APP}"
VIAddVersionKey FileDescription "${APP} installer"
VIAddVersionKey CompanyName "Omar Chereef"
VIAddVersionKey LegalCopyright "Copyright (c) 2026 Omar Chereef"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION StartApp
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"
!insertmacro MUI_LANGUAGE "French"

!ifndef NATIVE
LangString NeedWebView ${LANG_ENGLISH} "TakeNote needs Microsoft WebView2, and it could not be installed automatically. Install it from https://go.microsoft.com/fwlink/p/?LinkId=2124703 and start TakeNote again."
LangString NeedWebView ${LANG_ARABIC} "يحتاج TakeNote إلى Microsoft WebView2 ولم يمكن تثبيته تلقائيًا. ثبّته من https://go.microsoft.com/fwlink/p/?LinkId=2124703 ثم شغّل TakeNote من جديد."
LangString NeedWebView ${LANG_FRENCH} "TakeNote a besoin de Microsoft WebView2, qui n'a pas pu être installé automatiquement. Installez-le depuis https://go.microsoft.com/fwlink/p/?LinkId=2124703 puis relancez TakeNote."
!endif
LangString StillOpen ${LANG_ENGLISH} "TakeNote is still open. Close it, then click Retry."
LangString StillOpen ${LANG_ARABIC} "ما زال TakeNote مفتوحًا. أغلقه ثم اضغط إعادة المحاولة."
LangString StillOpen ${LANG_FRENCH} "TakeNote est encore ouvert. Fermez-le, puis cliquez sur Réessayer."

; Waits until TakeNote.exe can be replaced. Asks a running copy to close first, so it can save.
!macro CloseApp un
Function ${un}CloseApp
  StrCpy $1 0
  retry:
  ${IfNot} ${FileExists} "$INSTDIR\${EXE}"
    Return
  ${EndIf}
  ClearErrors
  FileOpen $0 "$INSTDIR\${EXE}" a
  ${IfNot} ${Errors}
    FileClose $0
    Return
  ${EndIf}
  IntOp $1 $1 + 1
  ${If} $1 == 2
    nsExec::Exec 'taskkill /IM "${EXE}"'
    Pop $0
  ${EndIf}
  ${If} $1 == 14
    nsExec::Exec 'taskkill /F /IM "${EXE}"'
    Pop $0
  ${EndIf}
  ${If} $1 > 20
    StrCpy $1 0
    IfSilent 0 +3
      SetErrorLevel 2
      Quit
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(StillOpen)" IDRETRY retry
    Quit
  ${EndIf}
  Sleep 500
  Goto retry
FunctionEnd
!macroend
!insertmacro CloseApp ""
!insertmacro CloseApp "un."

; Gives a shortcut TakeNote's taskbar identity, so a pinned icon and the open window are one.
!macro ShortcutAppId lnk
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("${lnk}",${STGM_READWRITE})'
      ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}",.r2)'
      ${If} $2 P<> 0
        System::Call 'Oleaut32::SysAllocString(w "${APP_ID}") i.r3'
        System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r4'
        System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},,&i4 $3)p.r5'
        ${IPropertyStore::SetValue} $2 '($4,$5)'
        System::Call 'Oleaut32::SysFreeString(p $3)'
        System::Free $4
        System::Free $5
        ${IPropertyStore::Commit} $2 ""
        ${IUnknown::Release} $2 ""
        ${IPersistFile::Save} $1 '("${lnk}",1)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

; The type names are the ones TakeNote 1.x registered, so "always open with TakeNote" choices stay valid.
!define TNOTE_TYPE "TakeNote Note"
!define TXT_TYPE "Text Document"
!macro FileType ext type
  File "${ext}.ico"
  WriteRegStr HKCU "Software\Classes\${type}" "" "${type}"
  WriteRegStr HKCU "Software\Classes\${type}\DefaultIcon" "" "$INSTDIR\${ext}.ico"
  WriteRegStr HKCU "Software\Classes\${type}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${type}\shell\open" "" "Open with ${APP}"
  WriteRegStr HKCU "Software\Classes\${type}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  WriteRegStr HKCU "Software\Classes\.${ext}\OpenWithProgids" "${type}" ""
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "TakeNote needs 64-bit Windows 10 or 11." /SD IDOK
    Quit
  ${EndIf}
FunctionEnd

Function StartApp
  ; through Explorer, so TakeNote does not inherit anything from the installer
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
FunctionEnd

!ifndef NATIVE
Function InstallWebView2
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW2_CLIENT}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\${WEBVIEW2_CLIENT}" "pv"
  ${EndIf}
  ${If} $0 != ""
  ${AndIf} $0 != "0.0.0.0"
    Return
  ${EndIf}
  DetailPrint "Microsoft WebView2..."
  InitPluginsDir
  nsExec::ExecToLog `powershell -NoProfile -ExecutionPolicy Bypass -Command "[Net.ServicePointManager]::SecurityProtocol='Tls12'; Invoke-WebRequest -UseBasicParsing 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile '$PLUGINSDIR\webview2.exe'"`
  Pop $0
  StrCpy $0 1
  ${If} ${FileExists} "$PLUGINSDIR\webview2.exe"
    ExecWait '"$PLUGINSDIR\webview2.exe" /silent /install' $0
  ${EndIf}
  ${If} $0 != 0
    MessageBox MB_ICONEXCLAMATION "$(NeedWebView)" /SD IDOK
  ${EndIf}
FunctionEnd
!endif

Section
  SetShellVarContext current
  Call CloseApp

  ; files of the Electron version (1.x)
  ${If} ${FileExists} "$INSTDIR\resources\app.asar"
    RMDir /r "$INSTDIR\locales"
    RMDir /r "$INSTDIR\resources"
    Delete "$INSTDIR\*.pak"
    Delete "$INSTDIR\LICENSE.electron.txt"
    Delete "$INSTDIR\LICENSES.chromium.html"
    Delete "$INSTDIR\d3dcompiler_47.dll"
    Delete "$INSTDIR\dxcompiler.dll"
    Delete "$INSTDIR\dxil.dll"
    Delete "$INSTDIR\ffmpeg.dll"
    Delete "$INSTDIR\icudtl.dat"
    Delete "$INSTDIR\libEGL.dll"
    Delete "$INSTDIR\libGLESv2.dll"
    Delete "$INSTDIR\snapshot_blob.bin"
    Delete "$INSTDIR\v8_context_snapshot.bin"
    Delete "$INSTDIR\vk_swiftshader.dll"
    Delete "$INSTDIR\vk_swiftshader_icd.json"
    Delete "$INSTDIR\vulkan-1.dll"
    Delete "$INSTDIR\uninstallerIcon.ico"
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "${BIN}\${EXE}"
!ifndef NATIVE
  ; only needed by builds made with the GNU toolchain
  File /nonfatal "${BIN}\WebView2Loader.dll"
!endif
  WriteUninstaller "$INSTDIR\${UNINST_EXE}"

  ; .tnote belongs to TakeNote; .txt is only offered in "Open with"
  !insertmacro FileType "tnote" "${TNOTE_TYPE}"
  !insertmacro FileType "txt" "${TXT_TYPE}"
  WriteRegStr HKCU "Software\Classes\.tnote" "" "${TNOTE_TYPE}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  ; name and icon of the notifications
  WriteRegStr HKCU "Software\Classes\AppUserModelId\${APP_ID}" "DisplayName" "${APP}"

  WriteRegStr HKCU "Software\${GUID}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Omar Chereef"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\${UNINST_EXE}" /currentuser'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINST_EXE}" /currentuser /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"

  ; an update does not bring back a desktop shortcut that was deleted
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${If} ${Errors}
  ${OrIf} ${FileExists} "$DESKTOP\${APP}.lnk"
    CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}"
    !insertmacro ShortcutAppId "$DESKTOP\${APP}.lnk"
  ${EndIf}
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}"
  !insertmacro ShortcutAppId "$SMPROGRAMS\${APP}.lnk"

!ifndef NATIVE
  Call InstallWebView2
!endif

  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R1
  ${IfNot} ${Errors}
    Call StartApp
  ${EndIf}
SectionEnd

; Notes and settings are never touched.
Section Uninstall
  SetShellVarContext current
  Call un.CloseApp
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\tnote.ico"
  Delete "$INSTDIR\txt.ico"
  Delete "$INSTDIR\${UNINST_EXE}"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP}.lnk"

  DeleteRegKey HKCU "Software\Classes\.tnote"
  DeleteRegKey HKCU "Software\Classes\${TNOTE_TYPE}"
  DeleteRegKey HKCU "Software\Classes\${TXT_TYPE}"
  DeleteRegValue HKCU "Software\Classes\.txt\OpenWithProgids" "${TXT_TYPE}"
  ; TakeNote 1.x made itself the default for .txt and kept the previous one here
  ReadRegStr $0 HKCU "Software\Classes\.txt" ""
  ${If} $0 == "${TXT_TYPE}"
    ReadRegStr $1 HKCU "Software\Classes\.txt" "${TXT_TYPE}_backup"
    ${If} $1 == ""
      DeleteRegValue HKCU "Software\Classes\.txt" ""
    ${Else}
      WriteRegStr HKCU "Software\Classes\.txt" "" "$1"
    ${EndIf}
  ${EndIf}
  DeleteRegValue HKCU "Software\Classes\.txt" "${TXT_TYPE}_backup"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\${APP_ID}"
  DeleteRegKey HKCU "Software\${GUID}"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
