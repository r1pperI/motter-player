# Puts the present state as one commit on the branch "public", without the notes that are only for
# the work on this computer. Pushing is a separate step: git push origin public:main
param([Parameter(Mandatory)][string]$Message)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
Set-Location (Split-Path -Parent $PSScriptRoot)
if (git status --short) { throw 'Commit first.' }
$own = 'CLAUDE.md', 'START-RU.txt', 'PROGRESS.md', 'own', 'notes', 'screens', 'docs/program.md', 'docs/spotify.md'
$env:GIT_INDEX_FILE = "$pwd\tools\publish.index"
try {
    git read-tree HEAD
    git rm -r -q --cached --ignore-unmatch -- $own
    $tree = git write-tree
} finally {
    Remove-Item Env:GIT_INDEX_FILE
    Remove-Item "$pwd\tools\publish.index" -ErrorAction SilentlyContinue
}
$parent = git for-each-ref --format='%(objectname)' refs/heads/public
if ($parent -and (git rev-parse "$parent^{tree}") -eq $tree) { return 'Nothing new to publish.' }
$commit = if ($parent) { git commit-tree $tree -p $parent -m $Message } else { git commit-tree $tree -m $Message }
if (-not $commit) { throw 'The commit could not be made.' }
git update-ref refs/heads/public $commit
git log -1 --stat --format='%h %an <%ae> %s' public | Select-Object -Last 1
"public is at $commit"
