# telier's integration for zsh, found through ZDOTDIR: the user's startup
# files run as always, with their own ZDOTDIR (TELIER_ZDOTDIR, if they had
# one), and .zshrc here runs, at the first prompt, the program that telier
# asks for.

__telier_dotdir=$ZDOTDIR
if (( ${+TELIER_ZDOTDIR} )); then
    ZDOTDIR=$TELIER_ZDOTDIR
    builtin unset TELIER_ZDOTDIR
else
    builtin unset ZDOTDIR
fi
if [[ -r ${ZDOTDIR:-$HOME}/.zshenv ]]; then
    builtin source ${ZDOTDIR:-$HOME}/.zshenv
fi
if [[ -o interactive ]]; then
    # Back to this folder for .zshrc, remembering the user's.
    __telier_user_dotdir_set=${+ZDOTDIR}
    __telier_user_dotdir=$ZDOTDIR
    ZDOTDIR=$__telier_dotdir
fi
builtin unset __telier_dotdir
