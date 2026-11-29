# bash completion for catchledger
_catchledger_completions() {
    local cur prev
    COMPREPLY=()
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"
    case "$prev" in
        --repo-label|--cost-per-minute|--price-per-input-token|--price-per-output-token)
            return 0
            ;;
    esac
    if [[ "$cur" == -* ]] || [[ ${COMP_CWORD} -eq 1 && -z "$cur" ]]; then
        COMPREPLY=( $(compgen -W "--ci-history --git-log --git-repo --canaryfield-results --output --report --packs-dir --repo-label --cost-per-minute --token-usage --token-output --price-per-input-token --price-per-output-token --check-ledger --check-report --check-packs --check-token-cost -h --help" -- "$cur") )
        return 0
    fi
    local IFS=$'\n'
    COMPREPLY=( $(compgen -f -- "$cur") )
}
complete -o filenames -F _catchledger_completions catchledger
