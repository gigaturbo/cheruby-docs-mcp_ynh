#!/bin/bash

# Shared steps between install, upgrade and restore.

rerank_model_file="jina-reranker-v2-base-multilingual-Q8_0.gguf"
vad_file="ggml-silero-v6.2.0.bin"

# Settings with no install question. Defaults only: an upgrade keeps whatever
# the config panel has since set.
docs_default_settings() {
    ynh_app_setting_set_default --key=healthcheck_enabled --value=0
    ynh_app_setting_set_default --key=healthcheck_url --value=""
    # Installs from before the one user: the gateway's user, or the first user of the folders.
    ynh_app_setting_set_default --key=docs_user \
        --value="${whoopy_user:-$(awk 'NF {print $1; exit}' <<< "${folders:-}")}"
    # The token's folders, named whoopy_folders before 0.16.0.
    ynh_app_setting_set_default --key=mcp_folders --value="${whoopy_folders:-}"
    ynh_app_setting_delete --key=whoopy_folders
    # The user's own token on all the folders, gone with 0.16.0: one token, mcp_token.
    ynh_app_setting_delete --key="token_$docs_user"
    ynh_app_setting_set_default --key=embed_model --value=embeddinggemma_300m_q8
    ynh_app_setting_set_default --key=remote_url --value="http://127.0.0.1:4000"
    ynh_app_setting_set_default --key=remote_model --value=""
    ynh_app_setting_set_default --key=ocr_model --value=""
    ynh_app_setting_set_default --key=speech_model --value=whisper_small_q8
    ynh_app_setting_set_default --key=speech_engine --value=local
    # Stored with dashes before 0.22.1, which YunoHost's panel schema refuses.
    if [[ "$embed_model" == *-* ]]; then
        embed_model=${embed_model//-/_}
        ynh_app_setting_set --key=embed_model --value="$embed_model"
    fi
    if [[ "$speech_model" == *-* ]]; then
        speech_model=${speech_model//-/_}
        ynh_app_setting_set --key=speech_model --value="$speech_model"
    fi
    # Stored as pi before 0.22.0.
    if [ "$speech_engine" = pi ]; then
        speech_engine=local
        ynh_app_setting_set --key=speech_engine --value=local
    fi
    ynh_app_setting_set_default --key=speech_remote_model --value=""
    local key

    # The app password the 0.5 test build made with occ, now pasted in the panel.
    set +o xtrace
    if [ -n "$(ynh_app_setting_get --key=nextcloud_token)" ]; then
        ynh_app_setting_set --key=nextcloud_password --value="$(ynh_app_setting_get --key=nextcloud_token)"
    fi
    set -o xtrace
    ynh_app_setting_delete --key=nextcloud_token
    ynh_app_setting_delete --key=nextcloud_token_user

    # The gateway's token, under the name every MCP app here uses since 0.11.0~ynh2.
    set +o xtrace
    if [ -n "$(ynh_app_setting_get --key=whoopy_token)" ]; then
        ynh_app_setting_set --key=mcp_token --value="$(ynh_app_setting_get --key=whoopy_token)"
    fi
    set -o xtrace
    ynh_app_setting_delete --key=whoopy_token

    for key in syncthing_enabled local_enabled nextcloud_enabled; do
        ynh_app_setting_set_default --key="$key" --value=0
    done
    for key in syncthing_folders syncthing_writable local_folders local_writable nextcloud_account \
        nextcloud_folders nextcloud_writable; do
        ynh_app_setting_set_default --key="$key" --value=""
    done

    # Installs from before the sources: each of the user's folders becomes the
    # Syncthing folder on that path and with that label, or a local folder.
    if [ -n "${folders:-}" ]; then
        local line user rest label path sync_label sync_path ignore found syncs="" locals=""
        while IFS= read -r line; do
            read -r user rest <<< "$line"
            [ -z "$user" ] && continue
            label=${rest%%=*}
            path=${rest#*=}
            if [ "$user" != "$docs_user" ]; then
                ynh_print_warn "Folders: $label of $user is left out: the app now serves $docs_user only."
                ynh_app_setting_delete --key="token_$user"
                continue
            fi
            found=""
            while IFS=$'\t' read -r sync_label sync_path ignore _; do
                if [ "$sync_path" = "$path" ] && [ "$(docs_label "$sync_label")" = "$label" ]; then
                    found=$sync_label
                fi
            done < <(docs_syncthing_folders)
            if [ -n "$found" ]; then
                syncs+="${syncs:+,}$found"
            else
                locals+="${locals:+$'\n'}$label=$path"
            fi
        done <<< "$folders"
        if [ -n "$syncs" ]; then
            syncthing_enabled=1
            syncthing_folders=$syncs
        fi
        if [ -n "$locals" ]; then
            local_enabled=1
            local_folders=$locals
        fi
        for key in syncthing_enabled syncthing_folders local_enabled local_folders; do
            ynh_app_setting_set --key="$key" --value="${!key}"
        done
        ynh_app_setting_delete --key=folders
        ynh_app_setting_delete --key=whoopy_user
    fi
    docs_embed_model
    docs_speech_model
}

# Installs from before 0.14: the schedule, the quiet hours and the filters
# leave the panel for the page's settings.json. While index_schedule is set
# the move never completed, so the panel's values win over a file a failed
# upgrade left. What the old panel took but the page refuses is replaced,
# with a warning, never a failed upgrade. Written as the app, so root never
# writes through a link in its folder. Needs the binary, for the check.
docs_move_page_settings() {
    local file="/var/lib/$app/settings.json" key tmp why
    mkdir -p "/var/lib/$app"
    chown "$app:$app" "/var/lib/$app"
    chmod 700 "/var/lib/$app"
    # Saved as pi before 0.22.0, which the page now refuses. As the app, like the page.
    runuser -u "$app" -- sh -c 'umask 077 && jq -e ".embed == \"pi\"" "$1" > /dev/null 2>&1 || exit 0
        jq ".embed = \"local\"" "$1" > "$1.new" && mv "$1.new" "$1"' sh "$file"
    [ -n "${index_schedule:-}" ] || return 0
    tmp=$(mktemp)
    # Tags settings hold their values joined by ",".
    jq -n --arg schedule "$index_schedule" --arg cron "${index_calendar:-}" --arg quiet "${index_quiet:-}" \
        --arg so "${syncthing_only:-}" --arg sk "${syncthing_skip:-}" --arg lo "${local_only:-}" \
        --arg lk "${local_skip:-}" --arg no "${nextcloud_only:-}" --arg nk "${nextcloud_skip:-}" '
        def tags: split(",") | map(select((gsub("^/+|/+$"; "") | length > 0)
            and length <= 200 and (test("[[:cntrl:]]") | not)))[:100];
        {schedule: $schedule, cron: $cron, quiet: $quiet,
         filters: ({syncthing: {only: ($so | tags), skip: ($sk | tags)},
                    local: {only: ($lo | tags), skip: ($lk | tags)},
                    nextcloud: {only: ($no | tags), skip: ($nk | tags)}}
                   | with_entries(select((.value.only + .value.skip) | length > 0)))}' > "$tmp"
    if ! why=$("$install_dir/bin/cheruby-docs" check-settings "$tmp" 2>&1); then
        ynh_print_warn "Index schedule: ${why##*: } The quiet hours are now 01-06, and a custom schedule hourly: change them on the app's page, Config tab."
        jq '.quiet = "01-06" | if .schedule == "custom" then .schedule = "hourly" else . end' "$tmp" > "$tmp.new"
        mv "$tmp.new" "$tmp"
        "$install_dir/bin/cheruby-docs" check-settings "$tmp" > /dev/null 2>&1 || echo '{}' > "$tmp"
    fi
    runuser -u "$app" -- sh -c 'umask 077 && cat > "$1"' sh "$file" < "$tmp"
    ynh_safe_rm "$tmp"
    for key in index_schedule index_calendar index_quiet syncthing_only syncthing_skip local_only local_skip \
        nextcloud_only nextcloud_skip; do
        ynh_app_setting_delete --key="$key"
    done
    ynh_print_info "The index schedule, the quiet hours and the filters are now on the app's page, Config tab."
}

# Syncthing's folders, one "<label>\t<path>\t<ignorePerms>\t<type>" per line,
# type such as sendreceive or receiveonly, read from its config file where the
# YunoHost Syncthing package keeps it. Nothing when Syncthing is not installed.
docs_syncthing_folders() {
    local dir file
    [ -f /etc/yunohost/apps/syncthing/settings.yml ] || return 0
    dir=$(ynh_app_setting_get --app=syncthing --key=install_dir)
    for file in "$dir/.config/syncthing/config.xml" "$dir/.local/state/syncthing/config.xml"; do
        [ -f "$file" ] || continue
        # Top-level folders only: the one under <defaults> is a template.
        # Nothing before the binary is installed, as during an upgrade from 0.10.
        [ ! -x "$install_dir/bin/cheruby-docs" ] || "$install_dir/bin/cheruby-docs" syncthing-folders "$file"
        return 0
    done
}

# Where this server's Nextcloud is, from its package's settings: nc_host,
# nc_account (nextcloud_account, or the app's user) and nc_url, that
# account's WebDAV root as the units reach it, on loopback. Returns 1 when
# Nextcloud is not installed.
docs_nextcloud_where() {
    [ -f /etc/yunohost/apps/nextcloud/settings.yml ] || return 1
    nc_host=$(ynh_app_setting_get --app=nextcloud --key=domain)
    nc_account=${nextcloud_account:-$docs_user}
    nc_url="https://127.0.0.1$(ynh_app_setting_get --app=nextcloud --key=path | sed 's|/*$||')/remote.php/dav/files/$(jq -rn --arg a "$nc_account" '$a | @uri')"
}

# "<code> <permissions>" for an app password on a folder of the account: the
# HTTP code, 207 when it can be read, 000 when Nextcloud does not answer, and
# Nextcloud's permission letters for the account there, C and K when it may
# add files and folders. Needs the trace off: the password goes to curl on
# stdin, never on its command line.
docs_nextcloud_code() { # <path in the account> <password>
    local quoted answer
    quoted=$(jq -rn --arg p "$1" '$p | split("/") | map(select(length > 0) | @uri) | join("/")')
    answer=$(curl --silent --write-out '\n%{http_code}' --max-time 20 --config - \
        --resolve "$nc_host:443:127.0.0.1" --request PROPFIND --header "Depth: 0" \
        --header "Content-Type: application/xml" \
        --data '<?xml version="1.0"?><d:propfind xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns"><d:prop><oc:permissions/></d:prop></d:propfind>' \
        "https://$nc_host${nc_url#https://127.0.0.1}/$quoted" \
        <<< "user = \"$(sed 's/["\\]/\\&/g' <<< "$nc_account"):$2\"" || true)
    echo "${answer##*$'\n'} $(grep -o 'permissions>[A-Z]*<' <<< "$answer" | head -n 1 | tr -dc 'A-Z')"
}

# The tool label of a Syncthing folder: "Android Pictures" is Android_Pictures.
docs_label() {
    LC_ALL=C sed 's/[^A-Za-z0-9_.-]/_/g; s/^[^A-Za-z0-9]*//' <<< "$1"
}

# The folders of the turned-on sources, from the settings' variables, into
# folder_path[label] and folder_source[label], and folder_writable[label] for
# those marked writable. A bad entry is left out and described in
# folder_error, one line each, a bad writable mark in write_error: the panel
# refuses to save them, while an upgrade or a restore, which cannot ask, goes
# on without them.
docs_collect_folders() {
    declare -gA folder_path=() folder_source=() folder_writable=()
    folder_error=""
    write_error=""
    # The same labels from the web admin and from a shell in another locale.
    local LC_ALL=C
    local candidates="" sync_label path ignore kind line label source wanted key
    local -A names=([syncthing]="Syncthing" [local]="Local storage" [nextcloud]="Nextcloud") kinds=()
    if [ "${syncthing_enabled:-0}" = 1 ]; then
        local -A synced=()
        while IFS=$'\t' read -r sync_label path ignore kind; do
            synced[$sync_label]=$path
            kinds[$(docs_label "$sync_label")]=$kind
        done < <(docs_syncthing_folders)
        [ ${#synced[@]} -gt 0 ] || folder_error+="Syncthing: no folder found. Is Syncthing installed?"$'\n'
        local -a picked=()
        IFS=, read -ra picked <<< "${syncthing_folders:-}"
        [ ${#picked[@]} -gt 0 ] || picked=("${!synced[@]}")
        for wanted in "${picked[@]}"; do
            if [ -z "${synced[$wanted]+x}" ]; then
                folder_error+="Syncthing has no folder '$wanted'."$'\n'
                continue
            fi
            candidates+="syncthing"$'\t'"$(docs_label "$wanted")"$'\t'"${synced[$wanted]}"$'\n'
        done
    fi
    if [ "${local_enabled:-0}" = 1 ]; then
        while IFS= read -r line; do
            line=$(sed 's/^[[:space:]]*//; s/[[:space:]]*$//' <<< "$line")
            [[ -z "$line" || "$line" == \#* ]] && continue
            if [[ "$line" != *=* ]]; then
                folder_error+="Local storage: '$line' needs <Label>=<path>."$'\n'
                continue
            fi
            candidates+="local"$'\t'"${line%%=*}"$'\t'"${line#*=}"$'\n'
        done <<< "${local_folders:-}"
    fi
    if [ "${nextcloud_enabled:-0}" = 1 ] && ! docs_nextcloud_where; then
        folder_error+="Nextcloud: it is not installed."$'\n'
    elif [ "${nextcloud_enabled:-0}" = 1 ]; then
        # Empty opens the whole account.
        while IFS= read -r line; do
            line=$(sed 's/^[[:space:]]*//; s/[[:space:]]*$//' <<< "$line")
            [[ -z "$line" || "$line" == \#* ]] && continue
            if [[ "$line" != *=* ]]; then
                folder_error+="Nextcloud: '$line' needs <Label>=<folder in the account>."$'\n'
                continue
            fi
            candidates+="nextcloud"$'\t'"${line%%=*}"$'\t'"nextcloud:/$(sed 's|^/*||' <<< "${line#*=}")"$'\n'
        done <<< "${nextcloud_folders:-Nextcloud=/}"
    fi
    while IFS=$'\t' read -r source label path; do
        [ -z "$source" ] && continue
        if ! [[ "$label" =~ ^[A-Za-z0-9][A-Za-z0-9_.-]*$ ]]; then
            folder_error+="${names[$source]}: '$label' is not a label: letters, digits, _ . - and no space."$'\n'
        elif [ -n "${folder_path[$label]+x}" ]; then
            folder_error+="${names[$source]}: the label $label is already a ${names[${folder_source[$label]}]} folder."$'\n'
        elif [ "$source" = nextcloud ] && [[ "${path#nextcloud:}/" == */.* || "$path" == *'"'* ]]; then
            folder_error+="Nextcloud: '${path#nextcloud:}' must be a folder of the account, without hidden names, .. or quotes."$'\n'
        elif [ "$source" = nextcloud ]; then
            folder_path[$label]=$(sed 's|//*|/|g' <<< "$path")
            folder_source[$label]=$source
        elif ! [[ "$path" == /* && "$path" != *:* && "$path" != *'"'* ]]; then
            folder_error+="${names[$source]}: '$path' must be absolute, without : or quotes."$'\n'
        elif [ ! -d "$path" ]; then
            folder_error+="${names[$source]}: '$path' is not a folder."$'\n'
        else
            folder_path[$label]=$path
            folder_source[$label]=$source
        fi
    done <<< "$candidates"

    # Labels as the tools show them. Syncthing reverts what is written in a
    # receive-only folder; the multimedia and backup shares stay read-only.
    local -a marked=()
    for source in syncthing local nextcloud; do
        key=${source}_enabled
        [ "${!key:-0}" = 1 ] || continue
        key=${source}_writable
        IFS=, read -ra marked <<< "${!key:-}"
        for label in "${marked[@]}"; do
            if [ "${folder_source[$label]:-}" != "$source" ]; then
                write_error+="${names[$source]}: no folder $label to make writable."$'\n'
            elif [ "$source" = syncthing ] && [ "${kinds[$label]:-}" = receiveonly ]; then
                write_error+="Syncthing: $label is receive-only, and Syncthing would revert what is written there."$'\n'
            elif [[ "${folder_path[$label]}/" == /home/yunohost.multimedia/* || "${folder_path[$label]}/" == /home/yunohost.backup/* ]]; then
                write_error+="${names[$source]}: $label is in a YunoHost multimedia or backup share, which stays read-only."$'\n'
            else
                folder_writable[$label]=1
            fi
        done
    done
}

# ping.env for the ping unit: the check's URL, or nothing when the feature is
# off. Root 600: anyone holding the URL can ping the check.
docs_write_ping() {
    if [ "$healthcheck_enabled" = "1" ]; then
        echo "HC_URL=$healthcheck_url" > "$install_dir/ping.env"
    else
        echo "HC_URL=" > "$install_dir/ping.env"
    fi
    chown root:root "$install_dir/ping.env"
    chmod 600 "$install_dir/ping.env"
}

# The tool server's binary and PDFium, checked downloads. Code is root-owned
# and read by the app user through its group: a stolen process cannot
# rewrite what it runs. After docs_fetch_llama, which empties bin/, and only
# with the units stopped: a running binary cannot be overwritten.
docs_install_binary() {
    mkdir -p "$install_dir/bin"
    ynh_safe_rm "$install_dir/bin/cheruby-docs"
    ynh_setup_source --dest_dir="$install_dir/bin" --source_id="cheruby_docs"
    chmod 750 "$install_dir/bin/cheruby-docs"
    # The app's command on the PATH: `token` itself, the rest passed to the binary.
    ynh_config_add --template="cheruby-docs-mcp" --destination="$install_dir/bin/$app"
    chmod 750 "$install_dir/bin/$app"
    ln -sf "$install_dir/bin/$app" "/usr/local/bin/$app"
    ynh_safe_rm "$install_dir/pdfium"
    ynh_setup_source --dest_dir="$install_dir/pdfium" --source_id="pdfium"
}

# The embedding model chosen in the panel: its source in the manifest, its
# file, its family (one embed::query_prefix knows) and the memory its
# server may take. Each GGUF carries its own pooling and end token.
docs_embed_model() {
    case "${embed_model:-}" in
        embeddinggemma_300m_q8) model_source=model model_family=embeddinggemma model_memory=1G ;;
        embeddinggemma_300m_q4) model_source=model_gemma_q4 model_family=embeddinggemma model_memory=1G ;;
        jina_embeddings_v5_text_nano_q8) model_source=model_jina_q8 model_family=jina-embeddings-v5-text-nano model_memory=1G ;;
        jina_embeddings_v5_text_nano_q4) model_source=model_jina_q4 model_family=jina-embeddings-v5-text-nano model_memory=1G ;;
        qwen3_embedding_600m_q8) model_source=model_qwen_q8 model_family=qwen3-embedding model_memory=2G ;;
        qwen3_embedding_600m_q4) model_source=model_qwen_q4 model_family=qwen3-embedding model_memory=2G ;;
        *)
            ynh_print_warn "Embedding model: no '${embed_model:-}'; EmbeddingGemma 300M Q8 is used."
            model_source=model model_family=embeddinggemma model_memory=1G
            ;;
    esac
    model_file=$(ynh_read_manifest "resources.sources.$model_source.rename")
}

# The chosen embedding model in model/, beside the reranker, before the one it
# replaces goes, so a failed download leaves the old one in place.
docs_fetch_model() {
    local file
    [ -f "$install_dir/model/$model_file" ] \
        || ynh_setup_source --dest_dir="$install_dir/model" --source_id="$model_source"
    for file in "$install_dir"/model/*.gguf; do
        [ "${file##*/}" = "$model_file" ] || [ "${file##*/}" = "$rerank_model_file" ] || ynh_safe_rm "$file"
    done
    ynh_app_setting_set --key=llama_fingerprint --value="$(docs_llama_fingerprint)"
}

# llama-server, the release build/llama-server.sh made for the Pi 5, and the
# embedding and reranking models beside it. A downloaded file has no execute
# bit, and docs_configure's chmod u=rwX would not add one.
docs_fetch_llama() {
    ynh_safe_rm "$install_dir/bin"
    ynh_setup_source --dest_dir="$install_dir/bin" --source_id="llama_server"
    chmod 750 "$install_dir/bin/llama-server"
    ynh_safe_rm "$install_dir/model"
    ynh_setup_source --dest_dir="$install_dir/model" --source_id="rerank_model"
    docs_fetch_model
}

# The speech model chosen in the panel: its source in the manifest, its file,
# the name transcripts give it and the memory whisper-server may take.
docs_speech_model() {
    case "${speech_model:-}" in
        whisper_small_q8) speech_source=speech_model speech_name="whisper small" speech_memory=1G ;;
        whisper_large_v3_turbo_q8) speech_source=speech_model_large speech_name="whisper large-v3-turbo" speech_memory=2G ;;
        *)
            ynh_print_warn "Speech model: no '${speech_model:-}'; whisper small is used."
            speech_source=speech_model speech_name="whisper small" speech_memory=1G
            ;;
    esac
    speech_file=$(ynh_read_manifest "resources.sources.$speech_source.rename")
}

# whisper-server, the release build/whisper-server.sh made for the Pi 5, with
# the chosen speech model and Silero VAD, in speech/: llama's bin/ is emptied
# whenever llama-server is fetched again. The chosen model is fetched before
# the one it replaces goes, so a failed download leaves the old one in place.
docs_fetch_speech() {
    local file
    mkdir -p "$install_dir/speech"
    ynh_safe_rm "$install_dir/speech/whisper-server"
    ynh_setup_source --dest_dir="$install_dir/speech" --source_id="whisper_server"
    chmod 750 "$install_dir/speech/whisper-server"
    [ -f "$install_dir/speech/$vad_file" ] \
        || ynh_setup_source --dest_dir="$install_dir/speech" --source_id="vad_model"
    [ -f "$install_dir/speech/$speech_file" ] \
        || ynh_setup_source --dest_dir="$install_dir/speech" --source_id="$speech_source"
    for file in "$install_dir"/speech/*.bin; do
        [ "${file##*/}" = "$speech_file" ] || [ "${file##*/}" = "$vad_file" ] || ynh_safe_rm "$file"
    done
    ynh_app_setting_set --key=speech_fingerprint --value="$(docs_speech_fingerprint)"
}

# What speech/ holds, and how it is put there.
docs_speech_fingerprint() {
    { ynh_read_manifest "resources.sources.whisper_server.sha256"; ynh_read_manifest "resources.sources.$speech_source.sha256"
      ynh_read_manifest "resources.sources.vad_model.sha256"
      declare -f docs_fetch_speech; } | sha256sum | cut -d' ' -f1
}

# What bin/ and model/ hold, and how they are put there.
docs_llama_fingerprint() {
    { ynh_read_manifest "resources.sources.llama_server.sha256"; ynh_read_manifest "resources.sources.$model_source.sha256"
      ynh_read_manifest "resources.sources.rerank_model.sha256"
      declare -f docs_fetch_llama; } | sha256sum | cut -d' ' -f1
}

# Before an upgrade stops anything: a failed download mid-upgrade makes
# Yunohost remove the app, then restore it.
docs_check_downloads() {
    local url
    for url in "$(ynh_read_manifest "resources.sources.cheruby_docs.url")" \
        "$(ynh_read_manifest "resources.sources.pdfium.url")" \
        "$(ynh_read_manifest "resources.sources.llama_server.url")" \
        "$(ynh_read_manifest "resources.sources.$model_source.url")" \
        "$(ynh_read_manifest "resources.sources.rerank_model.url")" \
        "$(ynh_read_manifest "resources.sources.whisper_server.url")" \
        "$(ynh_read_manifest "resources.sources.$speech_source.url")" \
        "$(ynh_read_manifest "resources.sources.vad_model.url")"; do
        curl --silent --show-error --head --location --output /dev/null --max-time 15 "$url" \
            || ynh_die "$url cannot be reached; nothing was changed. Retry the upgrade later."
    done
}

# The sources' settings become: folders.json (the user's folders and their
# sources; the filters are the page's, in settings.json), index.env (the Nextcloud app password, no MCP token) and docs.env
# (the tokens), both root 600, the units' read-only bind mounts, and the
# groups the units join to read the folders on disk. Each token is made once
# and kept in the settings.
# Never name a local "path" here: ynh_config_add_nginx fills __PATH__ from $path.
docs_configure() {
    local label folder group token line nextcloud_env="" nc_ready=0
    local -A groups_seen=()
    # Every folder on disk for the indexer; read-only or writable for the tool server.
    bind_paths=""
    read_paths=""
    write_paths=""
    groups=""
    docs_move_page_settings
    docs_collect_folders
    while IFS= read -r line; do
        [ -n "$line" ] && ynh_print_warn "$line Left out."
    done <<< "$folder_error"
    while IFS= read -r line; do
        [ -n "$line" ] && ynh_print_warn "$line It stays read-only."
    done <<< "$write_error"

    # The app password is pasted in the panel; without it, the Nextcloud
    # folders are left out. Only the nc_ready flag leaves the untraced part.
    set +o xtrace
    if printf '%s\n' "${folder_source[@]}" | grep -qx nextcloud; then
        token=$(ynh_app_setting_get --key=nextcloud_password)
        if [ -n "$token" ]; then
            nextcloud_env="DOCS_NEXTCLOUD_URL=$nc_url"$'\n'"DOCS_NEXTCLOUD_HOST=$nc_host"
            nextcloud_env+=$'\n'"DOCS_NEXTCLOUD_USER=$nc_account"$'\n'"DOCS_NEXTCLOUD_PASSWORD=$token"
            nc_ready=1
        fi
        token=""
    fi
    set -o xtrace
    if [ "$nc_ready" = 0 ]; then
        for label in "${!folder_source[@]}"; do
            if [ "${folder_source[$label]}" = nextcloud ]; then
                ynh_print_warn "Nextcloud: no app password is saved in the config panel; $label is left out."
                unset "folder_path[$label]" "folder_source[$label]"
            fi
        done
    fi
    [ ${#folder_path[@]} -gt 0 ] || ynh_print_warn "No folder is open: turn on a source in the config panel."

    # The source picks the page's filters for the folder.
    local entries="{}"
    for label in "${!folder_path[@]}"; do
        folder=${folder_path[$label]}
        entries=$(jq -c --arg l "$label" --arg p "$folder" --arg s "${folder_source[$label]}" \
            --arg w "${folder_writable[$label]:-}" \
            '.[$l] = (if $p | startswith("nextcloud:") then {nextcloud: ($p | ltrimstr("nextcloud:"))} else {path: $p} end)
                     + {source: $s}
                     + (if $w == "1" then {writable: true} else {} end)' <<< "$entries")
        # Nextcloud's folders are read through Nextcloud, not on disk.
        [ "${folder_source[$label]}" = nextcloud ] && continue
        bind_paths+=" \"$folder\""
        if [ -n "${folder_writable[$label]:-}" ]; then
            write_paths+=" \"$folder\""
        else
            read_paths+=" \"$folder\""
        fi
        group=$(stat -c %G "$folder")
        if [ -z "${groups_seen[$group]:-}" ]; then
            groups_seen[$group]=1
            groups+=" $group"
        fi
    done
    jq --arg u "$docs_user" '{($u): .}' <<< "$entries" > "$install_dir/folders.json"
    # A leading space would reach the units as an empty path, which systemd warns about.
    bind_paths=${bind_paths# }
    read_paths=${read_paths# }
    write_paths=${write_paths# }

    # The MCP token opens mcp_folders (labels joined by ","), or all the
    # folders when empty. A label no longer among them is dropped.
    local mcp_labels="" wanted
    local -a picked=()
    IFS=, read -ra picked <<< "${mcp_folders:-}"
    for wanted in "${picked[@]}"; do
        if [ -n "${folder_path[$wanted]+x}" ]; then
            mcp_labels+="${mcp_labels:+:}$wanted"
        else
            ynh_print_warn "Folders the token opens: no folder '$wanted' any more; left out."
        fi
    done
    if [ ${#picked[@]} -eq 0 ]; then
        mcp_labels=$(printf '%s\n' "${!folder_path[@]}" | sed '/^$/d' | sort | paste -sd:)
    fi
    [ -n "$mcp_labels" ] || ynh_print_warn "The token opens no folder."

    # Changes with the model file or llama-server, either of which may change
    # the vectors.
    local model
    model="$(ynh_read_manifest "resources.sources.$model_source.sha256" | cut -c1-16)-$(ynh_read_manifest "resources.sources.llama_server.sha256" | cut -c1-16)"

    # The trace stays off while a token is in a variable: it would go to the
    # operation log and, unredacted, to yunohost-cli.log.
    set +o xtrace
    {
        echo "DOCS_FOLDERS_FILE=$install_dir/folders.json"
        echo "DOCS_INDEX_DIR=$data_dir"
        echo "DOCS_EMBED_URL=http://127.0.0.1:$port_embed"
        echo "DOCS_EMBED_MODEL=$model"
        echo "DOCS_EMBED_NAME=$model_family"
        echo "DOCS_SETTINGS_FILE=/var/lib/$app/settings.json"
        # Used by the runs the page sends to the remote server.
        echo "DOCS_REMOTE_URL=${remote_url:-}"
        echo "DOCS_REMOTE_MODEL=${remote_model:-}"
        echo "DOCS_REMOTE_KEY=$(ynh_app_setting_get --key=remote_key)"
        # Used by the reading of scans the page schedules.
        echo "DOCS_OCR_MODEL=${ocr_model:-}"
        echo "DOCS_OCR_KEY=$(ynh_app_setting_get --key=ocr_key)"
        [ -z "$nextcloud_env" ] || echo "$nextcloud_env"
    } > "$install_dir/index.env"
    {
        echo "DOCS_BIND=127.0.0.1"
        echo "DOCS_PORT=$port"
        echo "DOCS_FOLDERS_FILE=$install_dir/folders.json"
        echo "DOCS_INDEX_DIR=$data_dir"
        echo "DOCS_EMBED_URL=http://127.0.0.1:$port_embed"
        echo "DOCS_EMBED_MODEL=$model"
        echo "DOCS_EMBED_NAME=$model_family"
        echo "DOCS_RERANK_URL=http://127.0.0.1:$port_rerank"
        # The schedule, the quiet hours and the filters, which the page changes.
        echo "DOCS_SETTINGS_FILE=/var/lib/$app/settings.json"
        token=$(ynh_app_setting_get --key=mcp_token)
        token=${token:-$(ynh_string_random --length=48)}
        ynh_app_setting_set --key=mcp_token --value="$token"
        echo "DOCS_TOKEN=$token"
        echo "DOCS_USER=$docs_user"
        echo "DOCS_TOKEN_FOLDERS=$mcp_labels"
        echo "DOCS_PAGE_PORT=$port_page"
        token=$(ynh_app_setting_get --key=panel_token)
        token=${token:-$(ynh_string_random --length=64)}
        ynh_app_setting_set --key=panel_token --value="$token"
        echo "DOCS_PANEL_TOKEN=$token"
        # transcribe_file: whisper-server here, and the remote server when the panel
        # allows it.
        echo "DOCS_SPEECH_URL=http://127.0.0.1:$port_speech"
        echo "DOCS_SPEECH_MODEL=$speech_name"
        echo "DOCS_SPEECH_ENGINE=${speech_engine:-local}"
        echo "DOCS_SPEECH_REMOTE_URL=${remote_url:-}"
        echo "DOCS_SPEECH_REMOTE_MODEL=${speech_remote_model:-}"
        echo "DOCS_SPEECH_REMOTE_KEY=$(ynh_app_setting_get --key=speech_remote_key)"
        [ -z "$nextcloud_env" ] || echo "$nextcloud_env"
        token=""
    } > "$install_dir/docs.env"
    nextcloud_env=""
    set -o xtrace

    chown -R root:"$app" "$install_dir"
    chmod -R u=rwX,g=rX,o= "$install_dir"
    chown root:root "$install_dir/docs.env" "$install_dir/index.env"
    chmod 600 "$install_dir/docs.env" "$install_dir/index.env"
    # run_index's requests, which the server may write and the path unit watches.
    mkdir -p "$data_dir/requests" "$data_dir/transcripts"
    chown -R "$app:$app" "$data_dir"
    chmod 700 "$data_dir/requests" "$data_dir/transcripts"
    docs_write_ping
    docs_firewall

    ynh_config_add_systemd
    ynh_config_add_systemd --service="$app-embed" --template="embed.service"
    ynh_config_add_systemd --service="$app-rerank" --template="rerank.service"
    ynh_config_add_systemd --service="$app-speech" --template="speech.service"
    # Started by its path unit only, so written, not enabled.
    ynh_config_add --template="index.service" --destination="/etc/systemd/system/$app-index.service"
    ynh_config_add --template="index.path" --destination="/etc/systemd/system/$app-index.path"
    ynh_config_add --template="ping@.service" --destination="/etc/systemd/system/$app-ping@.service"
    mkdir -p "/etc/systemd/system/$app-ping@0.service.d"
    ynh_config_add --template="ping-success.conf" --destination="/etc/systemd/system/$app-ping@0.service.d/success.conf"
    systemctl daemon-reload
    # nginx sends the panel token, read untraced; ynh_config_add_nginx
    # substitutes it with the trace off.
    set +o xtrace
    panel_token=$(ynh_app_setting_get --key=panel_token)
    ynh_config_add_nginx
    panel_token=""
    set -o xtrace
    docs_page_access
    yunohost service add "$app" --description="Cheruby Docs, MCP tools on users' folders"
    yunohost service add "$app-embed" --description="Cheruby Docs, embedding model for the search index"
    yunohost service add "$app-rerank" --description="Cheruby Docs, reranking model for search results"
    yunohost service add "$app-speech" --description="Cheruby Docs, speech to text for transcribe_file"
}

# The page shows the docs user's folders and index: that user alone may open
# it, whatever the permission held before, a change of user included.
docs_page_access() {
    local who
    for who in $(yunohost user permission info "$app.main" --output-as json | jq -r '.allowed[]'); do
        [ "$who" = "$docs_user" ] || ynh_permission_update --permission=main --remove="$who"
    done
    ynh_permission_update --permission=main --add="$docs_user"
}

# The app's user reaches on loopback only the ports it needs (B-P-5): a
# table in /etc/nftables.d, which every boot and firewall reload loads after
# its flush. A file nftables cannot load would leave the host with no
# firewall at boot, so the whole set is checked before this table is loaded
# alone, leaving the other tables as they are. A set already broken without
# it is the host's problem, not this table's: warned, never fatal, so an
# upgrade or a restore does not fail on it.
docs_firewall() {
    local uid ports remote_port baseline=1 file="/etc/nftables.d/$app.conf"
    uid=$(id -u "$app")
    ports="$port_embed, $port_rerank, $port_speech, 443"
    remote_port=$(sed -n 's|^http://127\.0\.0\.1:\([0-9]*\)/\?$|\1|p' <<< "${remote_url:-}")
    [ -z "$remote_port" ] || ports+=", $remote_port"
    [ -e "$file" ] && mv "$file" "$file.previous"
    nft -c -f /etc/nftables.conf > /dev/null 2>&1 || baseline=0
    ynh_config_add --template="nftables.conf" --destination="$file"
    if [ "$baseline" = 1 ] && ! nft -c -f /etc/nftables.conf; then
        ynh_safe_rm "$file"
        [ -e "$file.previous" ] && mv "$file.previous" "$file"
        ynh_die "nftables refuses the new $file; the previous one is kept and nothing was loaded."
    fi
    ynh_safe_rm "$file.previous"
    if [ "$baseline" = 0 ]; then
        ynh_print_warn "The host's nftables set fails to load without this app's table: check /etc/nftables.conf and /etc/nftables.d. This table is loaded alone meanwhile."
        nft -c -f "$file" || ynh_die "nftables refuses $file."
    fi
    nft -f "$file"
}

# The embedding server first: the tool server and the indexer call it. It
# answers /health once its model is loaded. Search goes on without the
# reranking server, so nothing waits for it.
docs_start() {
    ynh_systemctl --service="$app-rerank" --action="restart"
    ynh_systemctl --service="$app-speech" --action="restart"
    ynh_systemctl --service="$app-embed" --action="restart"
    local i
    for i in $(seq 1 60); do
        curl --silent --fail --output /dev/null "http://127.0.0.1:$port_embed/health" && break
        [ "$i" = 60 ] && ynh_die "The embedding server did not answer within two minutes: journalctl -u $app-embed"
        sleep 2
    done
    # Started beside the embedding server, but it may load a little later.
    for i in $(seq 1 10); do
        curl --silent --fail --output /dev/null "http://127.0.0.1:$port_rerank/health" && break
        [ "$i" = 10 ] && ynh_print_warn "The reranking server does not answer yet; search runs in a rougher order until it does: journalctl -u $app-rerank"
        sleep 2
    done
    # transcribe_file only: nothing else waits for it.
    for i in $(seq 1 10); do
        curl --silent --fail --output /dev/null "http://127.0.0.1:$port_speech/health" && break
        [ "$i" = 10 ] && ynh_print_warn "The speech server does not answer yet; transcribe_file fails until it does: journalctl -u $app-speech"
        sleep 2
    done
    ynh_systemctl --service="$app" --action="restart" --log_path="systemd" \
        --wait_until="cheruby-docs: MCP at" --timeout=60
    # Starts the runs the tool server asks for: its schedule's and run_index's.
    systemctl enable "$app-index.path" --quiet
    systemctl restart "$app-index.path"
}

# An index left by an earlier install may cover other folders or belong to an
# older user id; the schedule rebuilds it. The scans read (<user>.ocr.sqlite,
# by file content) and the transcripts stay: they cost GPU hours, and a failed
# upgrade's restore runs this too, from an archive without them (B-P-12).
docs_clear_index() {
    local file
    for file in "$data_dir"/*; do
        case "$file" in *.ocr.sqlite | "$data_dir/transcripts") continue ;; esac
        [ -e "$file" ] && ynh_safe_rm "$file"
    done
    return 0
}

# Stops everything before files change under it; the path unit first, so no
# index run starts.
docs_stop() {
    systemctl stop "$app-index.path" "$app-index.service" --quiet 2>/dev/null || true
    ynh_systemctl --service="$app" --action="stop"
    systemctl stop "$app-embed" "$app-rerank" "$app-speech" --quiet 2>/dev/null || true
}

# The app's logo, shown by the webadmin and the portal, set only while it has
# none, so a logo chosen in the webadmin survives upgrades. PNG only.
docs_set_logo() {
    yunohost tools shell -c "
from yunohost.permission import user_permission_info
from yunohost.user import user_permission_update as update_tile
if not user_permission_info('$app.main').get('logo_hash'):
    update_tile('$app.main', logo=open('$YNH_APP_BASEDIR/conf/logo.png', 'rb'))
"
}
