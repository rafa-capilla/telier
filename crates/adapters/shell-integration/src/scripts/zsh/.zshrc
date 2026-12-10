# telier's integration for zsh (see .zshenv): the user's .zshrc, and then,
# at the first prompt, the program that telier asks for (TELIER_RUN: a file
# with its words, each ended by a NUL), which is read once and removed.

if (( __telier_user_dotdir_set )); then
    ZDOTDIR=$__telier_user_dotdir
else
    builtin unset ZDOTDIR
fi
builtin unset __telier_user_dotdir_set __telier_user_dotdir

if [[ -n ${TELIER_RUN-} ]]; then
    __telier_run_file=$TELIER_RUN
fi
builtin unset TELIER_RUN

if [[ -r ${ZDOTDIR:-$HOME}/.zshrc ]]; then
    builtin source ${ZDOTDIR:-$HOME}/.zshrc
fi

# Runs the program found on PATH (never a function, an alias or a builtin),
# with each word as one argument, as a job of this shell.
__telier_run() {
    add-zsh-hook -d precmd __telier_run
    builtin unfunction __telier_run
    local file=${__telier_run_file-}
    builtin unset __telier_run_file
    [[ -n $file ]] || builtin return 0
    local -a words
    local word program
    while IFS= builtin read -r -d '' word; do
        words+=("$word")
    done < $file
    command rm -f -- $file
    (( ${#words} )) || builtin return 0
    program=$(builtin whence -p -- ${words[1]})
    if [[ -z $program ]]; then
        builtin printf 'telier: %s: command not found\n' ${words[1]} >&2
        builtin return 127
    fi
    (builtin exec -a ${words[1]} $program "${(@)words[2,-1]}")
}

if [[ -n ${__telier_run_file-} ]]; then
    builtin autoload -Uz add-zsh-hook
    add-zsh-hook precmd __telier_run
else
    builtin unfunction __telier_run
fi
