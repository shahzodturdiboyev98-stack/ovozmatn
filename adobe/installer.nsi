Unicode true
!include "MUI2.nsh"
!define VER "1.2.0"
!define ID "uz.ovozmatn.premiere"
!ifndef SRC
  !define SRC "app"
!endif
Name "OvozMatn (Premiere Pro va After Effects)"
OutFile "OvozMatn-Adobe-Plugin-${VER}.exe"
; CEP panellar shu papkadan o'qiladi, administrator huquqi kerak emas
InstallDir "$APPDATA\Adobe\CEP\extensions\${ID}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VER}.0"
VIAddVersionKey "ProductName" "OvozMatn Adobe plugin"
VIAddVersionKey "FileDescription" "OvozMatn - Premiere Pro va After Effects paneli"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_TEXT "Premiere Pro yoki After Effects'ni qayta oching: Window > Extensions > OvozMatn"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Uzbek"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "English"
!define UK "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
; Uninstall.exe panel papkasidan tashqarida turadi: ichkaridagi begona fayl imzoni buzadi
!define UDIR "$LOCALAPPDATA\OvozMatn\premiere"
Section
  nsExec::Exec 'taskkill /IM ovozmatn-engine.exe /F'
  RMDir /r "$INSTDIR"
  SetOutPath "$INSTDIR"
  File /r "${SRC}/*.*"
  CreateDirectory "${UDIR}"
  WriteUninstaller "${UDIR}\Uninstall.exe"
  WriteRegStr HKCU "${UK}" "DisplayName" "OvozMatn (Premiere Pro, After Effects)"
  WriteRegStr HKCU "${UK}" "DisplayVersion" "${VER}"
  WriteRegStr HKCU "${UK}" "Publisher" "OvozMatn (open source)"
  WriteRegStr HKCU "${UK}" "UninstallString" '"${UDIR}\Uninstall.exe"'
SectionEnd
Section "Uninstall"
  RMDir /r "$APPDATA\Adobe\CEP\extensions\${ID}"
  Delete "${UDIR}\Uninstall.exe"
  RMDir "${UDIR}"
  DeleteRegKey HKCU "${UK}"
SectionEnd
