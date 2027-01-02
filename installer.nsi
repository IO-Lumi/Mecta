Unicode True
Name "Mecta"
OutFile "Mecta-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Mecta"
RequestExecutionLevel user
SetCompressor /SOLID lzma

; Version information
VIProductVersion "1.2.1.0"
VIAddVersionKey "ProductName" "Mecta"
VIAddVersionKey "FileDescription" "Mecta Installer"
VIAddVersionKey "FileVersion" "1.2.1"
VIAddVersionKey "ProductVersion" "1.2.1"
VIAddVersionKey "LegalCopyright" "Mecta"

!include "MUI2.nsh"

; Icons
!define MUI_ICON "installer-assets/icon.ico"
!define MUI_UNICON "installer-assets/icon.ico"

; Header logo
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "installer-assets/header.bmp"
!define MUI_HEADERIMAGE_RIGHT

; Welcome and finish image
!define MUI_WELCOMEFINISHPAGE_BITMAP "installer-assets/welcome.bmp"

!define MUI_ABORTWARNING

; Installation pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_RUN "$INSTDIR\mecta.exe"
!insertmacro MUI_PAGE_FINISH

; Uninstallation pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Languages
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

Function .onInit
    !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

; Installation
Section "Install"

    SetOutPath "$INSTDIR"

    File "target/x86_64-pc-windows-gnu/release/mecta.exe"
    File "LICENSE"

    ; Desktop shortcut
    CreateShortcut "$DESKTOP\Mecta.lnk" "$INSTDIR\mecta.exe"

    ; Start menu shortcuts
    CreateDirectory "$SMPROGRAMS\Mecta"
    CreateShortcut "$SMPROGRAMS\Mecta\Mecta.lnk" "$INSTDIR\mecta.exe"
    CreateShortcut "$SMPROGRAMS\Mecta\Uninstall.lnk" "$INSTDIR\Uninstall.exe"

    ; Uninstaller
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ; Windows installed apps registry
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "DisplayName" "Mecta"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "DisplayVersion" "1.2.1"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "DisplayIcon" "$INSTDIR\mecta.exe"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "UninstallString" '"$INSTDIR\Uninstall.exe"'

    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta" "NoRepair" 1

SectionEnd

; Uninstallation
Section "Uninstall"

    Delete "$DESKTOP\Mecta.lnk"
    Delete "$SMPROGRAMS\Mecta\Mecta.lnk"
    Delete "$SMPROGRAMS\Mecta\Uninstall.lnk"

    RMDir "$SMPROGRAMS\Mecta"

    Delete "$INSTDIR\mecta.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall.exe"

    RMDir "$INSTDIR"

    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Mecta"

SectionEnd
