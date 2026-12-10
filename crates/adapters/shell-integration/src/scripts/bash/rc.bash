# telier's integration for bash, read instead of ~/.bashrc: the user's
# startup files run as always, and then, at the first prompt, the program
# that telier asks for (TELIER_RUN: a file with its words, each ended by a
# NUL), which is read once and removed.

if [ -n "${TELIER_RUN-}" ]; then
    __telier_run_file=$TELIER_RUN
fi
builtin unset TELIER_RUN

if [ -r ~/.bashrc ]; then
    builtin source ~/.bashrc
fi

# Leaves PROMPT_COMMAND as it was.
__telier_forget() {
    if [ "${__telier_prompt_array-}" = 1 ]; then
        local kept=() entry
        for entry in "${PROMPT_COMMAND[@]}"; do
            [ "$entry" = __telier_run ] || kept+=("$entry")
        done
        PROMPT_COMMAND=("${kept[@]}")
    else
        PROMPT_COMMAND=${PROMPT_COMMAND#__telier_run}
        PROMPT_COMMAND=${PROMPT_COMMAND#; }
    fi
    builtin unset __telier_prompt_array
    builtin unset -f __telier_forget __telier_run
}

# Runs the program found on PATH (never a function, an alias or a builtin),
# with each word as one argument, as a job of this shell.
__telier_run() {
    local file=${__telier_run_file-}
    builtin unset __telier_run_file
    __telier_forget
    [ -n "$file" ] || builtin return 0
    local words=() word program
    while IFS= builtin read -r -d '' word; do
        words+=("$word")
    done < "$file"
    command rm -f -- "$file"
    [ "${#words[@]}" -gt 0 ] || builtin return 0
    program=$(builtin type -P -- "${words[0]}")
    if [ -z "$program" ]; then
        builtin printf 'telier: %s: command not found\n' "${words[0]}" >&2
        builtin return 127
    fi
    (builtin exec -a "${words[0]}" "$program" "${words[@]:1}")
}

if [ -n "${__telier_run_file-}" ]; then
    # Bash runs each element of an array since 5.1; before, only the first.
    if [ "${BASH_VERSINFO[0]}" -gt 5 ] || { [ "${BASH_VERSINFO[0]}" -eq 5 ] && [ "${BASH_VERSINFO[1]}" -ge 1 ]; }; then
        __telier_prompt_array=1
        PROMPT_COMMAND+=(__telier_run)
    else
        PROMPT_COMMAND="__telier_run${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
    fi
else
    builtin unset -f __telier_forget __telier_run
fi
