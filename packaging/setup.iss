; Setup for the user's own account, no administrator needed. Made by scripts\package-windows.ps1,
; which passes the name, the version, the folder of the project and the one with the pictures.
#ifndef Id
  #define Id "6E0B7C52-3C0D-4B0B-9A53-5B1C7B2F4D10"
#endif

[Setup]
AppId={{{#Id}}
AppName={#Name}
AppVersion={#Version}
AppPublisher={#Company}
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\{#Name}
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#Root}\dist
OutputBaseFilename={#Output}
SetupIconFile={#Root}\emblem\motter.ico
UninstallDisplayIcon={app}\{#Name}.exe
UninstallDisplayName={#Name}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark hidebevels
WizardBackColor=#0b0b0e
; The language of Windows is taken without asking.
ShowLanguageDialog=no
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.OurVersion=Version %1
uk.OurVersion=Версія %1
ru.OurVersion=Версия %1
pl.OurVersion=Wersja %1
de.OurVersion=Version %1
es.OurVersion=Versión %1
en.OurInstall=Install
uk.OurInstall=Встановити
ru.OurInstall=Установить
pl.OurInstall=Zainstaluj
de.OurInstall=Installieren
es.OurInstall=Instalar
en.OurUpdate=Update
uk.OurUpdate=Оновити
ru.OurUpdate=Обновить
pl.OurUpdate=Zaktualizuj
de.OurUpdate=Aktualisieren
es.OurUpdate=Actualizar
en.OurShortcut=Shortcut on the desktop
uk.OurShortcut=Ярлик на робочому столі
ru.OurShortcut=Ярлык на рабочем столе
pl.OurShortcut=Skrót na pulpicie
de.OurShortcut=Verknüpfung auf dem Desktop
es.OurShortcut=Acceso directo en el escritorio
en.OurInstalling=Installing…
uk.OurInstalling=Встановлення…
ru.OurInstalling=Установка…
pl.OurInstalling=Instalowanie…
de.OurInstalling=Wird installiert…
es.OurInstalling=Instalando…
en.OurDone=All set
uk.OurDone=Готово
ru.OurDone=Готово
pl.OurDone=Gotowe
de.OurDone=Fertig
es.OurDone=Listo
en.OurDoneWhy=%1 is installed
uk.OurDoneWhy=%1 встановлено
ru.OurDoneWhy=Программа %1 установлена
pl.OurDoneWhy=Program %1 jest zainstalowany
de.OurDoneWhy=%1 ist installiert
es.OurDoneWhy=%1 está instalado
en.OurOpen=Open
uk.OurOpen=Відкрити
ru.OurOpen=Открыть
pl.OurOpen=Otwórz
de.OurOpen=Öffnen
es.OurOpen=Abrir
en.OurBusy=The player is open
uk.OurBusy=Плеєр відкритий
ru.OurBusy=Плеер открыт
pl.OurBusy=Odtwarzacz jest otwarty
de.OurBusy=Der Player ist geöffnet
es.OurBusy=El reproductor está abierto
en.OurBusyWhy=It has to close to be updated
uk.OurBusyWhy=Щоб оновити, його треба закрити
ru.OurBusyWhy=Чтобы обновить, его нужно закрыть
pl.OurBusyWhy=Aby go zaktualizować, trzeba go zamknąć
de.OurBusyWhy=Zum Aktualisieren muss er geschlossen werden
es.OurBusyWhy=Hay que cerrarlo para actualizarlo
en.OurCloseIt=Close and continue
uk.OurCloseIt=Закрити й продовжити
ru.OurCloseIt=Закрыть и продолжить
pl.OurCloseIt=Zamknij i kontynuuj
de.OurCloseIt=Schließen und fortfahren
es.OurCloseIt=Cerrar y continuar
en.OurRemoving=Removing…
uk.OurRemoving=Видалення…
ru.OurRemoving=Удаление…
pl.OurRemoving=Usuwanie…
de.OurRemoving=Wird entfernt…
es.OurRemoving=Eliminando…

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
; First, because they are needed before anything is installed.
Source: "{#Pictures}\*.bmp"; Flags: dontcopy
Source: "{#Program}"; DestDir: "{app}"; DestName: "{#Name}.exe"; Flags: ignoreversion
Source: "{#Root}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
; For the window of the removal.
Source: "{#Root}\emblem\motter.ico"; DestDir: "{app}"; DestName: "emblem.ico"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Name}.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Name}.exe"; Tasks: desktopicon

[Registry]
; The program writes this itself when the listener asks for it in the settings.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#Name}"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\{#Name}.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\{#Name}.exe.previous"
Type: files; Name: "{app}\{#Name}.exe.update"

[Code]
{ One quiet window in place of the usual pages: the emblem, a name, one button. The usual pages
  still do the work, they only lie outside of what is seen. }

const
  WindowWidth = 420;
  WindowHeight = 460;
  Back = $0E0B0B;    { colors are written as blue, green, red }
  White = $F5F2F2;
  Gray = $A29A9A;
  CaptionColor = 35;
  CaptionTextColor = 36;
  CloseCross = $F060;

var
  Percent: Integer;
  Title, Under: TNewStaticText;
  Main, Shortcut: TBitmapButton;
  Track, Line: TBitmapImage;
  WantsShortcut, Asked: Boolean;

function DwmSetWindowAttribute(Window: HWND; Attribute: Integer; var Value: Integer; Size: Integer): Integer;
  external 'DwmSetWindowAttribute@dwmapi.dll stdcall delayload';

function GetSystemMenu(Window: HWND; Reset: Integer): THandle;
  external 'GetSystemMenu@user32.dll stdcall';

function EnableMenuItem(Menu: THandle; Item, How: Integer): Integer;
  external 'EnableMenuItem@user32.dll stdcall';

function S(Value: Integer): Integer;
begin
  Result := (Value * Percent + 50) div 100;
end;

{ The scales that there are pictures for. }
function NearestScale(Wanted: Integer): Integer;
var
  All: array of Integer;
  I: Integer;
begin
  All := [100, 125, 150, 175, 200, 225, 250, 300];
  Result := All[0];
  for I := 1 to High(All) do
    if Abs(All[I] - Wanted) < Abs(Result - Wanted) then
      Result := All[I];
end;

function Picture(Name: String): String;
begin
  Name := Name + '-' + IntToStr(Percent) + '.bmp';
  Result := ExpandConstant('{tmp}\') + Name;
  if not FileExists(Result) then
    ExtractTemporaryFile(Name);
end;

{ The bar above the window takes its color. Older Windows keeps its own dark bar. }
procedure PaintCaption(Form: TSetupForm);
var
  Value: Integer;
begin
  try
    Value := Back;
    DwmSetWindowAttribute(Form.Handle, CaptionColor, Value, 4);
    DwmSetWindowAttribute(Form.Handle, CaptionTextColor, Value, 4);
  except
  end;
end;

function AddText(Form: TSetupForm; Y, High, Size: Integer; Face: String; Color: Integer): TNewStaticText;
begin
  Result := TNewStaticText.Create(Form);
  Result.Parent := Form;
  Result.AutoSize := False;
  Result.Alignment := taCenter;
  Result.ShowAccelChar := False;
  Result.StyleElements := [];
  Result.Color := Back;
  Result.Font.Name := Face;
  Result.Font.Height := -S(Size);
  Result.Font.Color := Color;
  Result.SetBounds(S(16), S(Y), S(WindowWidth - 32), S(High));
end;

function AddImage(Form: TSetupForm; Name: String; X, Y, Wide, High: Integer): TBitmapImage;
begin
  Result := TBitmapImage.Create(Form);
  Result.Parent := Form;
  Result.BackColor := Back;
  Result.Bitmap.LoadFromFile(Picture(Name));
  Result.SetBounds(S(X), S(Y), S(Wide), S(High));
end;

function AddButton(Form: TSetupForm): TBitmapButton;
begin
  Result := TBitmapButton.Create(Form);
  Result.Parent := Form;
  Result.BackColor := Back;
  Result.Cursor := crHand;
end;

{ Two points around the picture are left for the ring of the Tab key. }
procedure PlaceButton(Button: TBitmapButton; Y: Integer);
begin
  Button.SetBounds((WizardForm.ClientWidth - Button.Bitmap.Width) div 2 - 2, S(Y) - 2, Button.Bitmap.Width + 4, Button.Bitmap.Height + 4);
  Button.Invalidate;
end;

procedure NameMain(Text: String);
var
  C: TCanvas;
begin
  Main.Caption := Text;
  Main.Bitmap.LoadFromFile(Picture('button'));
  C := Main.Bitmap.Canvas;
  C.Font.Name := 'Segoe UI Semibold';
  C.Font.Height := -S(16);
  C.Font.Color := Back;
  C.Brush.Style := bsClear;
  C.TextOut((Main.Bitmap.Width - C.TextWidth(Text)) div 2, (Main.Bitmap.Height - C.TextHeight(Text)) div 2 - S(1), Text);
  PlaceButton(Main, 316);
end;

procedure DrawShortcut;
var
  C: TCanvas;
  Name, Text: String;
  X: Integer;
begin
  if WantsShortcut then
    Name := 'on'
  else
    Name := 'off';
  Text := CustomMessage('OurShortcut');
  Shortcut.Caption := Text;
  { The picture has room for the text, what is left of it is cut away. }
  Shortcut.Bitmap.LoadFromFile(Picture(Name));
  C := Shortcut.Bitmap.Canvas;
  C.Font.Name := 'Segoe UI';
  C.Font.Height := -S(14);
  C.Font.Color := Gray;
  C.Brush.Style := bsClear;
  X := S(30);
  C.TextOut(X, (Shortcut.Bitmap.Height - C.TextHeight(Text)) div 2 - S(1), Text);
  Shortcut.Bitmap.Width := X + C.TextWidth(Text) + S(2);
  PlaceButton(Shortcut, 384);
end;

procedure MainClick(Sender: TObject);
begin
  if WizardForm.CurPageID = wpReady then begin
    if WantsShortcut then
      WizardSelectTasks('desktopicon')
    else
      WizardSelectTasks('!desktopicon');
  end;
  WizardForm.NextButton.OnClick(WizardForm.NextButton);
end;

procedure ShortcutClick(Sender: TObject);
begin
  WantsShortcut := not WantsShortcut;
  DrawShortcut;
end;

{ At the end Setup ignores the cross of the window. Here it closes without opening the program. }
procedure CloseQuery(Sender: TObject; var CanClose: Boolean);
begin
  if WizardForm.CurPageID = wpFinished then begin
    CanClose := False;
    if WizardForm.RunList.Items.Count > 0 then
      WizardForm.RunList.Checked[0] := False;
    WizardForm.NextButton.OnClick(WizardForm.NextButton);
  end;
end;

procedure InitializeWizard;
begin
  Percent := NearestScale(ScaleX(100));
  WizardForm.Color := Back;
  WizardForm.ClientWidth := S(WindowWidth);
  WizardForm.ClientHeight := S(WindowHeight);
  WizardForm.BorderIcons := [biSystemMenu];
  WizardForm.OnCloseQuery := @CloseQuery;
  { Not hidden, because Setup gives them the focus by itself. }
  WizardForm.OuterNotebook.Anchors := [akLeft, akTop];
  WizardForm.OuterNotebook.Left := -S(4000);
  WizardForm.NextButton.Left := -S(4000);
  WizardForm.BackButton.Left := -S(4000);
  WizardForm.CancelButton.Left := -S(4000);
  WizardForm.BackButton.TabStop := False;
  WizardForm.CancelButton.TabStop := False;
  WizardForm.Bevel.Visible := False;
  WizardForm.BeveledLabel.Visible := False;

  AddImage(WizardForm, 'emblem', (WindowWidth - 128) div 2, 52, 128, 128);
  Title := AddText(WizardForm, 206, 42, 30, 'Segoe UI Semibold', White);
  Under := AddText(WizardForm, 252, 24, 15, 'Segoe UI', Gray);
  Track := AddImage(WizardForm, 'track', (WindowWidth - 240) div 2, 336, 240, 4);
  Line := AddImage(WizardForm, 'line', (WindowWidth - 240) div 2, 336, 0, 4);
  Main := AddButton(WizardForm);
  Main.OnClick := @MainClick;
  Shortcut := AddButton(WizardForm);
  Shortcut.OnClick := @ShortcutClick;
  PaintCaption(WizardForm);
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := PageID = wpSelectTasks;
end;

procedure CurPageChanged(CurPageID: Integer);
var
  Works: Boolean;
begin
  Works := CurPageID = wpInstalling;
  Title.Caption := '{#Name}';
  case CurPageID of
    wpReady: begin
      { Only now it is known what was chosen the last time. }
      if not Asked then begin
        Asked := True;
        WantsShortcut := WizardIsTaskSelected('desktopicon');
        DrawShortcut;
      end;
      Under.Caption := FmtMessage(CustomMessage('OurVersion'), ['{#Version}']);
      if WizardForm.PrevAppDir = '' then
        NameMain(CustomMessage('OurInstall'))
      else
        NameMain(CustomMessage('OurUpdate'));
    end;
    wpPreparing: begin
      Title.Caption := CustomMessage('OurBusy');
      Under.Caption := CustomMessage('OurBusyWhy');
      NameMain(CustomMessage('OurCloseIt'));
    end;
    wpInstalling:
      Under.Caption := CustomMessage('OurInstalling');
    wpFinished: begin
      Title.Caption := CustomMessage('OurDone');
      Under.Caption := FmtMessage(CustomMessage('OurDoneWhy'), ['{#Name}']);
      NameMain(CustomMessage('OurOpen'));
      EnableMenuItem(GetSystemMenu(WizardForm.Handle, 0), CloseCross, 0);
    end;
  end;
  Main.Visible := not Works;
  Track.Visible := Works;
  Line.Visible := Works;
  Shortcut.Visible := CurPageID = wpReady;
  PaintCaption(WizardForm);
  WizardForm.Update;
end;

procedure CurInstallProgressChanged(CurProgress, MaxProgress: Integer);
begin
  if MaxProgress > 0 then begin
    Line.Width := MulDiv(Track.Width, CurProgress, MaxProgress);
    WizardForm.Update;
  end;
end;

{ Nothing is lost when the window is closed before the installation, so there is nothing to ask. }
procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  Confirm := CurPageID = wpInstalling;
end;

procedure InitializeUninstallProgressForm;
var
  Form: TUninstallProgressForm;
  Emblem: TBitmapImage;
begin
  Form := UninstallProgressForm;
  Percent := NearestScale(ScaleX(100));
  Form.Color := Back;
  Form.ClientWidth := S(WindowWidth);
  Form.ClientHeight := S(330);
  Form.OuterNotebook.Anchors := [akLeft, akTop];
  Form.OuterNotebook.Left := -S(4000);
  Form.CancelButton.Left := -S(4000);
  Form.Bevel.Visible := False;
  Form.BeveledLabel.Visible := False;
  Emblem := TBitmapImage.Create(Form);
  Emblem.Parent := Form;
  Emblem.SetBounds(S((WindowWidth - 128) div 2), S(52), S(128), S(128));
  { It takes the largest that fits and sets the size to it. }
  InitializeBitmapImageFromIcon(Emblem, ExpandConstant('{app}\emblem.ico'), Back, [128, 256]);
  Emblem.Left := (Form.ClientWidth - Emblem.Width) div 2;
  AddText(Form, 206, 42, 30, 'Segoe UI Semibold', White).Caption := '{#Name}';
  AddText(Form, 252, 24, 15, 'Segoe UI', Gray).Caption := CustomMessage('OurRemoving');
  PaintCaption(Form);
end;
