//! The Windows bridge publishes its credential only after installing a private DACL.

use std::net::{Ipv4Addr, TcpListener};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use vibeshape_automation::wire::{self, Descriptor};

use super::display;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// Pass the path as data. DirectorySecurity starts with an empty DACL, and the script confirms
// the resulting rule before returning any material that can authorize a connection.
const PRIVATE_DIRECTORY: &str = r#"
$ErrorActionPreference = 'Stop'
$path = $env:VIBESHAPE_PAIR_DIRECTORY
$user = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
$acl = [System.Security.AccessControl.DirectorySecurity]::new()
$acl.SetOwner($user)
$acl.SetAccessRuleProtection($true, $false)
$inherit = [System.Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
$rule = [System.Security.AccessControl.FileSystemAccessRule]::new($user, 'FullControl', $inherit, 'None', 'Allow')
$acl.SetAccessRule($rule)
Set-Acl -LiteralPath $path -AclObject $acl
$actual = Get-Acl -LiteralPath $path
$rules = @($actual.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier]))
if (!$actual.AreAccessRulesProtected -or $rules.Count -ne 1 -or $rules[0].IdentityReference.Value -ne $user.Value -or $rules[0].AccessControlType -ne 'Allow' -or $rules[0].InheritanceFlags -ne $inherit -or $rules[0].FileSystemRights -ne 'FullControl' -or $actual.GetOwner([System.Security.Principal.SecurityIdentifier]).Value -ne $user.Value) {
    throw 'The automation directory could not be made private.'
}
$bytes = New-Object byte[] 32
$rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
[Console]::WriteLine([BitConverter]::ToString($bytes).Replace('-', '').ToLowerInvariant())
"#;

pub(super) fn listen() -> Result<(tempfile::TempDir, TcpListener, Descriptor), String> {
    let profile = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("The current Windows user's local application data directory is unavailable.")?;
    let directory = tempfile::Builder::new()
        .prefix("vibeshape-mcp-")
        .tempdir_in(profile)
        .map_err(display)?;
    let powershell = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("Windows PowerShell is unavailable.")?
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let response = Command::new(powershell)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            PRIVATE_DIRECTORY,
        ])
        .env("VIBESHAPE_PAIR_DIRECTORY", directory.path())
        .output()
        .map_err(|_| "Windows PowerShell could not protect the pairing descriptor directory.")?;
    let secret = String::from_utf8_lossy(&response.stdout).trim().to_owned();
    if !response.status.success() || !wire::valid_secret(&secret) {
        return Err("Windows could not create a user-private pairing directory.".into());
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(display)?;
    let address = listener.local_addr().map_err(display)?;
    Ok((
        directory,
        listener,
        Descriptor {
            version: wire::VERSION,
            socket: format!("tcp://{address}"),
            secret,
        },
    ))
}
