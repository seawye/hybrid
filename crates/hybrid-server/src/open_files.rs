//! The limit of open files at the start ([`hybrid_platform::limits::raise_open_files`]): raised to the hard
//! limit, with a warning when it is short of what the configured players need.

/// Files the server keeps open besides its player connections: region files of several worlds,
/// logs, the plugins' libraries, admin connections.
const RESERVE: u64 = 512;

/// Raises the limit of open files and warns when it is short of what `max_players` players
/// need.
pub(crate) fn raise(max_players: i32) {
    let Some(limit) = hybrid_platform::limits::raise_open_files() else {
        return;
    };
    let needed = u64::try_from(max_players)
        .unwrap_or(0)
        .saturating_add(RESERVE);
    if limit < needed {
        log::warn!(
            "This process may open only {limit} files, but max-players={max_players} needs \
             about {needed} (one per connection, plus region and log files): past the limit \
             connections wait and region files cannot be opened. Raise it (ulimit -n, \
             LimitNOFILE= of a systemd service, --ulimit nofile= of docker)"
        );
    }
}
