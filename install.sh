#!/bin/sh
set -eu

fail() {
    printf 'metrixa installer: %s\n' "$*" >&2
    exit 1
}

check_target() {
    if [ -e "$bin_dir/metrixa" ] || [ -L "$bin_dir/metrixa" ]; then
        existing=$(readlink "$bin_dir/metrixa") || fail "Refusing to overwrite $bin_dir/metrixa."
        case "$existing" in
            "$data_dir/"*/metrixa) ;;
            *) fail "Refusing to overwrite $bin_dir/metrixa. It belongs to another installation." ;;
        esac
    fi
}

main() {
    case "$(uname -s)/$(uname -m)" in
        Linux/x86_64) ;;
        *) fail 'The prebuilt release currently supports Linux/WSL x86_64 only.' ;;
    esac
    for tool in curl sha256sum tar mktemp mkdir rm mv ln cmp readlink grep; do
        command -v "$tool" >/dev/null 2>&1 || fail "Required command not found: $tool."
    done
    case "${HOME:-}" in
        /*) ;;
        *) fail 'HOME must be an absolute path.' ;;
    esac
    data_home=${XDG_DATA_HOME:-"$HOME/.local/share"}
    case "$data_home" in
        /*) ;;
        *) fail 'XDG_DATA_HOME must be an absolute path.' ;;
    esac
    version=0.1.0
    expected_sha256=41a4518b3b2bbbddba033f68338ae6e6ae586bf37e94ab86822a2a73d6bab13c
    name="metrixa-v$version-x86_64-unknown-linux-musl"
    bin_dir="$HOME/.local/bin"
    data_dir="$data_home/metrixa"
    destination="$data_dir/$version"
    check_target
    mkdir -p "$data_dir"
    temp_dir=$(mktemp -d "$data_dir/.install.XXXXXX")
    trap 'rm -rf "$temp_dir"' 0
    trap 'exit 1' HUP INT TERM
    printf 'Downloading Metrixa %s...\n' "$version"
    curl --fail --silent --show-error --location --connect-timeout 15 --max-time 120 \
        --proto '=https' --proto-redir '=https' \
        "https://github.com/zhugez/metrixa/releases/download/v$version/$name.tar.gz" \
        --output "$temp_dir/$name.tar.gz"
    printf '%s  %s\n' "$expected_sha256" "$name.tar.gz" | (cd "$temp_dir" && sha256sum -c -)
    tar -xzf "$temp_dir/$name.tar.gz" -C "$temp_dir"
    [ "$("$temp_dir/$name/metrixa" --version)" = "metrixa $version" ] || fail 'The executable version does not match the release.'
    if [ -e "$destination" ] || [ -L "$destination" ]; then
        [ -d "$destination" ] && [ ! -L "$destination" ] && \
            cmp -s "$temp_dir/$name/metrixa" "$destination/metrixa" || \
            fail "Existing installation differs: $destination. Nothing was replaced."
    else
        mv "$temp_dir/$name" "$destination"
    fi
    mkdir -p "$bin_dir"
    check_target
    ln -s "$destination/metrixa" "$temp_dir/metrixa-link"
    mv -Tf "$temp_dir/metrixa-link" "$bin_dir/metrixa"
    printf 'Installed metrixa %s to %s/metrixa\n' "$version" "$bin_dir"
    case ":${PATH:-}:" in
        *":$bin_dir:"*) ;;
        *)
            shell=${SHELL:-sh}
            path_line='export PATH="$HOME/.local/bin:$PATH"'
            case "${shell##*/}" in
                bash) profile="$HOME/.bashrc" ;;
                zsh) mkdir -p "${ZDOTDIR:-$HOME}"; profile="${ZDOTDIR:-$HOME}/.zshrc" ;;
                sh|dash|ksh) profile="$HOME/.profile" ;;
                *) printf 'Add %s to your shell PATH.\n' "$bin_dir"; return ;;
            esac
            if [ ! -f "$profile" ] || ! grep -Fqx "$path_line" "$profile"; then
                printf '\n%s\n' "$path_line" >> "$profile"
            fi
            printf 'Open a new terminal to use metrixa.\n'
            ;;
    esac
}

main "$@"
