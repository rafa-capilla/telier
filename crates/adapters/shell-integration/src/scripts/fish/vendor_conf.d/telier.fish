# telier's integration for fish, found through XDG_DATA_DIRS: it puts that
# variable back as the user had it (TELIER_XDG_DATA_DIRS), and at the first
# prompt, after the user's configuration, runs the program that telier asks
# for (TELIER_RUN: a file with its words, each ended by a NUL), which is read
# once and removed.

if set -q TELIER_XDG_DATA_DIRS
    set -gx XDG_DATA_DIRS $TELIER_XDG_DATA_DIRS
    set -e TELIER_XDG_DATA_DIRS
else
    set -e XDG_DATA_DIRS
end

if set -q TELIER_RUN; and test -n "$TELIER_RUN"
    set -g __telier_run_file $TELIER_RUN
    set -e TELIER_RUN

    # At the first prompt, runs __telier_run as if typed (a fixed text, with
    # nothing of the words in it, and not kept in the history for the space
    # before it): a program started from an event cannot be suspended.
    function __telier_start --on-event fish_prompt
        functions -e __telier_start
        commandline --replace ' __telier_run'
        commandline --function execute
    end

    # Runs the program found on PATH (never a function or a builtin), with
    # each word as one argument, as a job of this shell.
    function __telier_run
        functions -e __telier_run
        set -l file $__telier_run_file
        set -e __telier_run_file
        set -l words (string split0 < $file)
        command rm -f -- $file
        set -q words[1]; or return 0
        if not command -q $words[1]
            printf 'telier: %s: command not found\n' $words[1] >&2
            return 127
        end
        command $words
    end
else
    set -e TELIER_RUN
end
