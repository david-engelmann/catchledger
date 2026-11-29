# PowerShell completion for catchledger
Register-ArgumentCompleter -Native -CommandName catchledger -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    if ($wordToComplete -like '-*') {
        $opts = @('--ci-history', '--git-log', '--git-repo', '--canaryfield-results', '--output', '--report', '--packs-dir', '--repo-label', '--cost-per-minute', '--token-usage', '--token-output', '--price-per-input-token', '--price-per-output-token', '--check-ledger', '--check-report', '--check-packs', '--check-token-cost', '-h', '--help')
        $opts | Where-Object { $_ -like "$wordToComplete*" } | ForEach-Object {
            [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterName', $_)
        }
    }
}
