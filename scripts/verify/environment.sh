# shellcheck shell=bash
# Nothing the caller has exported decides a check, but for the variables named below. A script sources this before its
# first assignment: it then starts again, as the same process, without the others. So none of the script's own names is
# an exported one, and no check inherits a setting. The scripts start with `bash -p`, which takes no function and no
# option from the environment and doesn't read BASH_ENV.
#
# What stays says where things are, how to reach the network and the database server, and how much a build writes, and
# the last line is what the scripts themselves ask for.
unset KEPT dropped name
KEPT=" _ PWD OLDPWD SHLVL HOME PATH USER LOGNAME SHELL TMPDIR LANG LC_ALL TERM RUSTUP_HOME CARGO_HOME PLAYWRIGHT_BROWSERS_PATH \
HTTP_PROXY HTTPS_PROXY ALL_PROXY NO_PROXY http_proxy https_proxy all_proxy no_proxy SSL_CERT_FILE SSL_CERT_DIR \
NODE_EXTRA_CA_CERTS CARGO_HTTP_CAINFO DEVELOPER_DIR SDKROOT PKG_CONFIG_PATH \
PGHOST PGPORT PGUSER PGPASSWORD PGPASSFILE PGSERVICE PGSERVICEFILE PGSSLMODE PGSSLROOTCERT PGSSLCERT PGSSLKEY \
CARGO_INCREMENTAL CARGO_PROFILE_DEV_DEBUG CARGO_PROFILE_TEST_DEBUG CARGO_BUILD_JOBS CARGO_TARGET_DIR \
POSTGRES ONLY LARAVEL_CLI FROM APPLICATION "
dropped=()
while IFS= read -r name; do
  case "$KEPT" in *" $name "*) ;; *) dropped+=(-u "$name") ;; esac
done <<< "$(compgen -e)"
# `env -u` also drops what bash can't unset, and puts no value, such as a password, on a command line.
case "${#dropped[@]} $-" in
  "0 "*p*) ;;
  *) exec env ${dropped[@]+"${dropped[@]}"} "$BASH" -p "$0" "$@"; exit 1 ;;
esac
unset KEPT dropped name
