; Inno Setup script for Arca.
;
; Produces a single setup.exe: wizard, license, folder choice, uninstaller in
; "Installed apps", and detection of a previous install so it upgrades instead
; of piling up. Handwriting that in Rust would mean reimplementing, badly, what
; this already does correctly.
;
; The install is per user: LocalAppData, HKCU only, no administrator. That also
; matches what the shell extension needs, since its registration lives in HKCU.
;
; Build it with:
;   ISCC.exe /DVersion=0.2.0 /DBinDir=..\target\x86_64-pc-windows-msvc\release ^
;            /DShellDir=arca-shell\target\x86_64-pc-windows-msvc\release windows\arca.iss

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef BinDir
  #define BinDir "..\target\x86_64-pc-windows-msvc\release"
#endif
#ifndef ShellDir
  #define ShellDir "arca-shell\target\x86_64-pc-windows-msvc\release"
#endif

#define AppName "Arca"
#define Publisher "Arca Project"
#define Url "https://github.com/beyondhumane/arca"
; Must match CLSID_ARCA_CLASSIC in arca-shell/src/lib.rs.
#define ClassicClsid "{{B528A7F3-C889-4C98-B052-5D7F7F778E14}"

[Setup]
AppId={{7C4E0E4A-6C0D-4C21-9E0B-2B5D0F1A9C77}
AppName={#AppName}
AppVersion={#Version}
AppPublisher={#Publisher}
AppPublisherURL={#Url}
AppSupportURL={#Url}
DefaultDirName={localappdata}\Programs\Arca
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=arca-setup-{#Version}-x86_64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Per user: no UAC prompt, and the shell extension registers in HKCU anyway.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName={#AppName} {#Version}
UninstallDisplayIcon={app}\arca-gui.exe
SetupIconFile=..\brand\arca-monolito.ico
ChangesEnvironment=yes
ChangesAssociations=yes
; The Restart Manager closes every process that has a file about to be replaced
; open, and the default filter includes *.dll. The Explorer keeps
; arca_shell.dll loaded, so it was the Explorer that got closed; with
; /NORESTARTAPPLICATIONS, which the in-app updater passes, nobody brought it
; back and the user was left with a black screen until they rebooted. The DLL is
; moved aside instead (see MoveShellDllAside), so only the executables, which
; are ours, are left for the Restart Manager to close.
CloseApplications=yes
CloseApplicationsFilter=*.exe

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "shellmenu"; Description: "{cm:TaskShellMenu}"; GroupDescription: "{cm:GroupIntegration}"
Name: "fileassoc"; Description: "{cm:TaskFileAssoc}"; GroupDescription: "{cm:GroupIntegration}"
; Off unless asked for: Explorer mounts disc images itself, and that stays the
; default either way.
Name: "fileassoc\iso"; Description: "{cm:TaskFileAssocIso}"; GroupDescription: "{cm:GroupIntegration}"; Flags: unchecked
Name: "addtopath"; Description: "{cm:TaskAddToPath}"; GroupDescription: "{cm:GroupIntegration}"

[CustomMessages]
english.TaskShellMenu=Add Arca to the Explorer context menu
english.TaskFileAssoc=Let Arca open ZIP, 7z, RAR, TAR and other archives
english.TaskFileAssocIso=Disc images (.iso) too
english.TaskAddToPath=Add the arca command to PATH
english.GroupIntegration=System integration:
spanish.TaskShellMenu=Anadir Arca al menu contextual del Explorador
spanish.TaskFileAssoc=Permitir que Arca abra ZIP, 7z, RAR, TAR y otros archivos comprimidos
spanish.TaskFileAssocIso=Tambien imagenes de disco (.iso)
spanish.TaskAddToPath=Anadir el comando arca al PATH
spanish.GroupIntegration=Integracion con el sistema:

[Files]
Source: "{#BinDir}\arca.exe";            DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\arca-gui.exe";        DestDir: "{app}"; Flags: ignoreversion
; What arca create --sfx puts in front of the ZIP; arca looks for it beside itself.
Source: "{#BinDir}\arca-sfx.exe";        DestDir: "{app}"; Flags: ignoreversion
; The Explorer loads this DLL and, by design, never unloads it: DllCanUnloadNow
; returns S_FALSE on purpose. So it stays locked while the Explorer is running.
; A locked file can still be renamed, so MoveShellDllAside renames it before the
; copy and this one lands in a free name. The Explorer is never closed.
Source: "{#ShellDir}\arca_shell.dll";    DestDir: "{app}"; Flags: ignoreversion
Source: "AppxManifest.xml";              DestDir: "{app}"; Flags: ignoreversion
; Present only when the release could sign it; see RegisterModernMenu.
Source: "{#ShellDir}\arca-shell.msix";   DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\LICENSE";                    DestDir: "{app}"; Flags: ignoreversion
Source: "..\RAR-NOTICES.txt";             DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md";                  DestDir: "{app}"; Flags: ignoreversion
Source: "assets\*";                      DestDir: "{app}\Assets"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\arca-gui.exe"

[Registry]
; uninsdeletekey on a child only removes that child, so the parent survives as
; an empty shell. These three entries own the whole subtree instead, which is
; what actually leaves the registry as it was found.
Root: HKCU; Subkey: "Software\Classes\CLSID\{#ClassicClsid}"; ValueType: none; Flags: uninsdeletekey; Tasks: shellmenu
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe"; ValueType: none; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca"; ValueType: none; Flags: uninsdeletekey; Tasks: fileassoc

; The classic context menu, the one behind "Show more options" and the only one
; on Windows 10. The modern menu comes from the sparse MSIX package instead;
; when that registers on Windows 11, KeepOneClassicMenu takes the file one back.
Root: HKCU; Subkey: "Software\Classes\CLSID\{#ClassicClsid}\InprocServer32"; ValueType: string; ValueName: ""; ValueData: "{app}\arca_shell.dll"; Flags: uninsdeletekey; Tasks: shellmenu
Root: HKCU; Subkey: "Software\Classes\CLSID\{#ClassicClsid}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"; Tasks: shellmenu
Root: HKCU; Subkey: "Software\Classes\*\shellex\ContextMenuHandlers\Arca"; ValueType: string; ValueName: ""; ValueData: "{#ClassicClsid}"; Flags: uninsdeletekey; Tasks: shellmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shellex\ContextMenuHandlers\Arca"; ValueType: string; ValueName: ""; ValueData: "{#ClassicClsid}"; Flags: uninsdeletekey; Tasks: shellmenu

; File associations. Three registrations are needed and one alone is not
; enough: the ProgID says how to open it, OpenWithProgids fills "Open with",
; and Capabilities plus RegisteredApplications is what puts Arca in
; Settings > Default apps.
Root: HKCU; Subkey: "Software\Classes\Arca.zip"; ValueType: string; ValueName: ""; ValueData: "ZIP archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.zip\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.zip\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.7z"; ValueType: string; ValueName: ""; ValueData: "7z archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.7z\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.7z\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.targz"; ValueType: string; ValueName: ""; ValueData: "GZ archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.targz\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.targz\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tgz"; ValueType: string; ValueName: ""; ValueData: "TAR.GZ archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tgz\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tgz\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.xz"; ValueType: string; ValueName: ""; ValueData: "XZ archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.xz\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.xz\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.txz"; ValueType: string; ValueName: ""; ValueData: "TAR.XZ archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.txz\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.txz\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.bz2"; ValueType: string; ValueName: ""; ValueData: "BZ2 archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.bz2\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.bz2\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tbz2"; ValueType: string; ValueName: ""; ValueData: "TAR.BZ2 archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tbz2\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tbz2\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tbz"; ValueType: string; ValueName: ""; ValueData: "TAR.BZ2 archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tbz\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tbz\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.zst"; ValueType: string; ValueName: ""; ValueData: "ZST archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.zst\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.zst\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tzst"; ValueType: string; ValueName: ""; ValueData: "TAR.ZST archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tzst\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tzst\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tar"; ValueType: string; ValueName: ""; ValueData: "TAR archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tar\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.tar\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.rar"; ValueType: string; ValueName: ""; ValueData: "RAR archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.rar\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.rar\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.cpio"; ValueType: string; ValueName: ""; ValueData: "CPIO archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.cpio\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.cpio\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.cab"; ValueType: string; ValueName: ""; ValueData: "CAB archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.cab\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.cab\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.lzh"; ValueType: string; ValueName: ""; ValueData: "LZH archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.lzh\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.lzh\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.lha"; ValueType: string; ValueName: ""; ValueData: "LZH archive"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.lha\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.lha\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Arca.iso"; ValueType: string; ValueName: ""; ValueData: "ISO disc image"; Flags: uninsdeletekey; Tasks: fileassoc\iso
Root: HKCU; Subkey: "Software\Classes\Arca.iso\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\arca-gui.exe,0"; Tasks: fileassoc\iso
Root: HKCU; Subkey: "Software\Classes\Arca.iso\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Tasks: fileassoc\iso

Root: HKCU; Subkey: "Software\Classes\.zip\OpenWithProgids"; ValueType: string; ValueName: "Arca.zip"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.7z\OpenWithProgids"; ValueType: string; ValueName: "Arca.7z"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.gz\OpenWithProgids"; ValueType: string; ValueName: "Arca.targz"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.tgz\OpenWithProgids"; ValueType: string; ValueName: "Arca.tgz"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.xz\OpenWithProgids"; ValueType: string; ValueName: "Arca.xz"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.txz\OpenWithProgids"; ValueType: string; ValueName: "Arca.txz"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.bz2\OpenWithProgids"; ValueType: string; ValueName: "Arca.bz2"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.tbz2\OpenWithProgids"; ValueType: string; ValueName: "Arca.tbz2"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.tbz\OpenWithProgids"; ValueType: string; ValueName: "Arca.tbz"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.zst\OpenWithProgids"; ValueType: string; ValueName: "Arca.zst"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.tzst\OpenWithProgids"; ValueType: string; ValueName: "Arca.tzst"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.tar\OpenWithProgids"; ValueType: string; ValueName: "Arca.tar"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.rar\OpenWithProgids"; ValueType: string; ValueName: "Arca.rar"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.cpio\OpenWithProgids"; ValueType: string; ValueName: "Arca.cpio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.cab\OpenWithProgids"; ValueType: string; ValueName: "Arca.cab"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.lzh\OpenWithProgids"; ValueType: string; ValueName: "Arca.lzh"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.lha\OpenWithProgids"; ValueType: string; ValueName: "Arca.lha"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.iso\OpenWithProgids"; ValueType: string; ValueName: "Arca.iso"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc\iso

; Windows shows FriendlyAppName in "Open with" and in Settings. Without it the
; list falls back to the executable name, which reads like something the user
; did not install on purpose.
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Arca"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\arca-gui.exe"" ""%1"""; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".zip"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".7z"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".gz"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".tgz"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".xz"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".txz"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".bz2"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".tbz2"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".tbz"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".zst"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".tzst"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".tar"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".rar"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".cpio"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".cab"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".lzh"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".lha"; ValueData: ""; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: string; ValueName: ".iso"; ValueData: ""; Tasks: fileassoc\iso

Root: HKCU; Subkey: "Software\Arca\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Arca"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast, safe archiver"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".zip"; ValueData: "Arca.zip"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".7z"; ValueData: "Arca.7z"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gz"; ValueData: "Arca.targz"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tgz"; ValueData: "Arca.tgz"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xz"; ValueData: "Arca.xz"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".txz"; ValueData: "Arca.txz"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bz2"; ValueData: "Arca.bz2"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tbz2"; ValueData: "Arca.tbz2"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tbz"; ValueData: "Arca.tbz"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".zst"; ValueData: "Arca.zst"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tzst"; ValueData: "Arca.tzst"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tar"; ValueData: "Arca.tar"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rar"; ValueData: "Arca.rar"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cpio"; ValueData: "Arca.cpio"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cab"; ValueData: "Arca.cab"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".lzh"; ValueData: "Arca.lzh"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".lha"; ValueData: "Arca.lha"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".iso"; ValueData: "Arca.iso"; Tasks: fileassoc\iso
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Arca"; ValueData: "Software\Arca\Capabilities"; Flags: uninsdeletevalue; Tasks: fileassoc

; Inno leaves alone the keys of a task that is not selected, so unticking disc
; images on a reinstall would keep the .iso registration of the previous one.
; With ValueType: none these only delete.
Root: HKCU; Subkey: "Software\Classes\Arca.iso"; ValueType: none; Flags: deletekey; Tasks: not fileassoc\iso
Root: HKCU; Subkey: "Software\Classes\.iso\OpenWithProgids"; ValueType: none; ValueName: "Arca.iso"; Flags: deletevalue; Tasks: not fileassoc\iso
Root: HKCU; Subkey: "Software\Classes\Applications\arca-gui.exe\SupportedTypes"; ValueType: none; ValueName: ".iso"; Flags: deletevalue; Tasks: not fileassoc\iso
Root: HKCU; Subkey: "Software\Arca\Capabilities\FileAssociations"; ValueType: none; ValueName: ".iso"; Flags: deletevalue; Tasks: not fileassoc\iso

[Code]
const
  ModernPackage = 'Arca.Archivador';

function RunHidden(const Command: string): Integer;
var
  Code: Integer;
begin
  Result := -1;
  if Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
          '-NoProfile -NonInteractive -InputFormat None -ExecutionPolicy Bypass -WindowStyle Hidden -Command "' + Command + '"',
          '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Result := Code;
end;

// The modern Windows 11 menu cannot be declared in the registry: it comes from
// a sparse MSIX package, which has to be registered through Add-AppxPackage.
// It needs Developer Mode, so a failure here is not fatal; the classic menu
// still works.
// Windows takes the package version from the manifest and shows it in
// Installed apps, so a fixed number there means every release looks like the
// same old one. Stamped from the version this installer was built with, right
// before registering.
procedure StampManifestVersion();
var
  Path, Text: string;
  Bytes: AnsiString;
begin
  Path := ExpandConstant('{app}\AppxManifest.xml');
  // LoadStringFromFile hands back the raw bytes and SaveStringToFile writes
  // them straight back out; the two conversions in between go through the
  // ANSI code page. That is lossless only while the manifest stays ASCII,
  // which is why it says so at the top and why the CI checks it.
  if LoadStringFromFile(Path, Bytes) then
  begin
    Text := Bytes;
    StringChangeEx(Text, 'Version="0.0.0.0"', 'Version="{#Version}.0"', True);
    Bytes := Text;
    SaveStringToFile(Path, Bytes, False);
  end;
end;

procedure UnregisterModernMenu();
begin
  RunHidden('Get-AppxPackage ' + ModernPackage + ' | Remove-AppxPackage -ErrorAction SilentlyContinue');
end;

// Two routes into the Windows 11 menu. A sparse package signed with a
// certificate the machine trusts installs for any user, with no Developer Mode;
// the release ships arca-shell.msix only when it could sign one. Without it the
// loose manifest is registered in development mode, which Windows accepts only
// with Developer Mode on, and otherwise the classic menu is all there is.
// Whatever was registered before goes first: a development registration and a
// signed one have different publishers, so both would stay and the menu would
// show Arca twice.
function RegisterModernMenu(): Boolean;
var
  Msix: string;
begin
  UnregisterModernMenu();
  Result := True;
  Msix := ExpandConstant('{app}\arca-shell.msix');
  if FileExists(Msix) then
  begin
    if RunHidden('Add-AppxPackage -Path ''' + Msix + ''' -ExternalLocation ''' +
                 ExpandConstant('{app}') + ''' -ErrorAction Stop') = 0 then
      exit;
  end;
  StampManifestVersion();
  Result := RunHidden('Add-AppxPackage -Register ''' + ExpandConstant('{app}\AppxManifest.xml') +
                      ''' -ExternalLocation ''' + ExpandConstant('{app}') + ''' -ErrorAction Stop') = 0;
end;

// Windows 11 copies the packaged command into "Show more options" for files,
// so with the classic handler also registered that menu listed Arca twice. Once
// the package is in, the classic file key written by [Registry] is taken back.
// Folders do not get that copy and keep the classic handler.
procedure KeepOneClassicMenu(ModernRegistered: Boolean);
var
  Version: TWindowsVersion;
begin
  GetWindowsVersionEx(Version);
  if ModernRegistered and (Version.Build >= 22000) then
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\*\shellex\ContextMenuHandlers\Arca');
end;

procedure AddToPath();
var
  Current: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Current) then
    Current := '';
  if Pos(LowerCase(ExpandConstant('{app}')), LowerCase(Current)) > 0 then
    exit;
  if (Current <> '') and (Current[Length(Current)] <> ';') then
    Current := Current + ';';
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Current + ExpandConstant('{app}'));
end;

procedure RemoveFromPath();
var
  Current: string;
  Target: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Current) then
    exit;
  Target := ExpandConstant('{app}');
  P := Pos(LowerCase(Target), LowerCase(Current));
  if P = 0 then
    exit;
  Delete(Current, P, Length(Target));
  StringChangeEx(Current, ';;', ';', True);
  if (Current <> '') and (Current[Length(Current)] = ';') then
    Delete(Current, Length(Current), 1);
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Current);
end;

// Earlier versions killed the Explorer here so that it would let go of
// arca_shell.dll. When Windows or the installer failed to start it again the
// desktop stayed black, and there is no safe way to know it will come back. So
// the Explorer is left alone: a DLL that is loaded cannot be deleted or written
// over, but it can be renamed within its volume. The running Explorer goes on
// using the old file under its new name until it next starts, and every new
// process loads the one just installed.
procedure DeleteOldShellDlls(const Dir: string);
var
  Found: TFindRec;
begin
  if FindFirst(Dir + '\arca_shell.*.old', Found) then
  try
    repeat
      DeleteFile(Dir + '\' + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

function MoveShellDllAside(const Dir: string): Boolean;
var
  Dll, Aside: string;
  N: Integer;
begin
  Result := True;
  Dll := Dir + '\arca_shell.dll';
  DeleteOldShellDlls(Dir);
  if not FileExists(Dll) then
    exit;
  if DeleteFile(Dll) then
    exit;
  for N := 1 to 1000 do
  begin
    Aside := Dir + '\arca_shell.' + IntToStr(N) + '.old';
    if not FileExists(Aside) then
    begin
      Result := RenameFile(Dll, Aside);
      exit;
    end;
  end;
  Result := False;
end;

// The uninstaller removes {app} with everything in it, and a loaded DLL there
// would keep the folder alive. %TEMP% is on the same volume for a per-user
// install, so the rename works there too, and the file is gone the next time
// the temporary folder is cleaned.
procedure MoveShellDllsOut(const Dir: string);
var
  Found: TFindRec;
begin
  MoveShellDllAside(Dir);
  if FindFirst(Dir + '\arca_shell.*.old', Found) then
  try
    repeat
      if not DeleteFile(Dir + '\' + Found.Name) then
        RenameFile(Dir + '\' + Found.Name,
                   ExpandConstant('{%TEMP}\arca_shell-') + GetDateTimeString('yyyymmddhhnnsszzz', #0, #0) + '-' + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

// Whether Arca itself asked for this install, updating in place.
function QuietUpgrade(): Boolean;
begin
  Result := ExpandConstant('{param:update|0}') = '1';
end;

// Whatever the user picked in Settings > Default apps points at one of our
// ProgIDs, and the uninstall is about to delete those. Leaving UserChoice
// behind pins the extension to a handler that no longer exists: the file then
// opens with nothing and Settings shows a broken entry that is awkward to undo.
//
// Writing a UserChoice is blocked by Windows, on purpose, because it is how an
// application would steal a default. Deleting one is allowed, and it puts the
// extension back to whatever Windows decides on its own.
procedure ForgetDefault(const Ext: string);
var
  Key, ProgId: string;
begin
  Key := 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\' + Ext + '\UserChoice';
  if RegQueryStringValue(HKCU, Key, 'ProgId', ProgId) then
    // Only ours. Somebody else's default is none of our business.
    if Copy(ProgId, 1, 5) = 'Arca.' then
      RegDeleteKeyIncludingSubkeys(HKCU, Key);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  // Before copying: on an upgrade the DLL is already loaded and locked.
  if CurStep = ssInstall then
    MoveShellDllAside(ExpandConstant('{app}'));

  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('shellmenu') then
      KeepOneClassicMenu(RegisterModernMenu());
    if WizardIsTaskSelected('addtopath') then
      AddToPath();
    // The [Registry] section has already taken back an earlier disc image
    // registration; a default pointing at it would now open nothing.
    if not WizardIsTaskSelected('fileassoc\iso') then
      ForgetDefault('.iso');
    // No manual SHChangeNotify here. ChangesAssociations=yes already makes
    // Setup notify the shell, and an earlier attempt to call it through
    // PowerShell left an unbalanced quote in -Command: powershell then waits
    // on stdin forever and the installer hangs after copying the files.
  end;
end;

procedure ForgetDefaults();
var
  Exts: array[0..17] of string;
  I: Integer;
begin
  Exts[0] := '.zip';
  Exts[1] := '.7z';
  Exts[2] := '.gz';
  Exts[3] := '.tgz';
  Exts[4] := '.xz';
  Exts[5] := '.txz';
  Exts[6] := '.bz2';
  Exts[7] := '.tbz2';
  Exts[8] := '.tbz';
  Exts[9] := '.zst';
  Exts[10] := '.tzst';
  Exts[11] := '.tar';
  Exts[12] := '.rar';
  Exts[13] := '.iso';
  Exts[14] := '.cpio';
  Exts[15] := '.cab';
  Exts[16] := '.lzh';
  Exts[17] := '.lha';
  for I := 0 to 17 do
    ForgetDefault(Exts[I]);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    UnregisterModernMenu();
    ForgetDefaults();
    RemoveFromPath();
    // Runs before the files are deleted, so a DLL the Explorer still holds
    // does not keep the install folder alive.
    MoveShellDllsOut(ExpandConstant('{app}'));
  end;
end;

[UninstallDelete]
; Registering the sparse MSIX package leaves this hidden folder behind, and
; Inno knows nothing about it, so the install directory would survive an
; uninstall with it inside.
Type: filesandordirs; Name: "{app}\microsoft.system.package.metadata"
Type: dirifempty; Name: "{app}"

[Run]
Filename: "{app}\arca-gui.exe"; Description: "{cm:LaunchProgram,Arca}"; Flags: nowait postinstall skipifsilent
; Cuando Arca se actualiza sola se cierra para dejarse reemplazar, y alguien
; tiene que volver a abrirla. Inno lo hace por su cuenta con el Restart Manager
; -- cierra lo que estorba y lo reabre -- pero medido no lo hizo: la ventana se
; fue y no volvio. Asi que se abre aqui, a mano y sin esperar, que es una linea
; y no depende de que el Restart Manager haga su parte.
Filename: "{app}\arca-gui.exe"; Flags: nowait; Check: QuietUpgrade
