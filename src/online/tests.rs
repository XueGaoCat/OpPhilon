//! Real loopback WebSocket, HTTP and importer tests. No user data or remote music.
use super::{
    media::Cache,
    transport::{Access, Endpoint, Event, Link},
};
use opphilon_room::{server::Server, *};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
pub(super) struct Peer {
    link: Link,
    room: Room,
    id: Id,
    access: Access,
    catalog: Vec<Pick>,
}
fn connect(addr: std::net::SocketAddr, create: bool) -> Link {
    let endpoint = Endpoint::parse(&addr.to_string()).unwrap();
    Link::open(
        endpoint,
        Request::Enter {
            version: PROTOCOL,
            create: create.then_some(Mode::Rotate),
            code: "TeSt 006".into(),
            name: "Pigeon".into(),
            avatar: 0,
            login: None,
        },
    )
    .unwrap()
}
fn event(link: &Link) -> Event {
    let start = Instant::now();
    loop {
        if let Some(e) = link.poll() {
            return e;
        }
        assert!(start.elapsed() < Duration::from_secs(8), "room timed out");
        sleep(Duration::from_millis(4));
    }
}
impl Peer {
    fn join(addr: std::net::SocketAddr, create: bool) -> Self {
        let link = connect(addr, create);
        loop {
            match event(&link) {
                Event::Welcome {
                    room,
                    id,
                    access,
                    catalog,
                    ..
                } => {
                    return Self {
                        link,
                        room,
                        id,
                        access,
                        catalog,
                    };
                }
                Event::Closed(e) => panic!("{e}"),
                _ => {}
            }
        }
    }
    fn wait(&mut self, want: impl Fn(&Room) -> bool) {
        let start = Instant::now();
        while !want(&self.room) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "room {:?}",
                self.room
            );
            match event(&self.link) {
                Event::State(room) => self.room = room,
                Event::Error(e) | Event::Closed(e) => panic!("{e}"),
                _ => {}
            }
        }
    }
    fn send(&self, action: Action) {
        self.link.act(&self.room, action);
    }
}

#[test]
fn live_chat_is_ordered_bounded_and_replayed_only_in_the_same_room() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
        .unwrap()
        .background()
        .unwrap();
    let host = Peer::join(server.addr, true);
    for n in 0..5 {
        assert!(host.link.chat(format!("测试 {n}")));
    }
    let mut spoken = Vec::new();
    let mut rejected = false;
    let start = Instant::now();
    while spoken.len() < 4 || !rejected {
        assert!(start.elapsed() < Duration::from_secs(8));
        match event(&host.link) {
            Event::Log(entries) => spoken.extend(
                entries
                    .into_iter()
                    .filter(|m| matches!(m.kind, LogKind::Chat { .. })),
            ),
            Event::ChatRejected(e) => {
                assert!(e.contains("过快"));
                rejected = true;
            }
            Event::Error(e) | Event::Closed(e) => panic!("{e}"),
            _ => {}
        }
    }
    for (i, m) in spoken.iter().enumerate() {
        assert_eq!(m.text, format!("测试 {i}"));
        assert!(matches!(m.kind,LogKind::Chat{from,..} if from==host.id));
    }
    let guest = connect(server.addr, false);
    loop {
        assert!(start.elapsed() < Duration::from_secs(12));
        match event(&guest) {
            Event::Welcome {
                history, moderated, ..
            } => {
                assert!(!moderated);
                assert!(history.windows(2).all(|v| v[0].seq < v[1].seq));
                assert_eq!(
                    history
                        .into_iter()
                        .filter(|m| matches!(m.kind, LogKind::Chat { .. }))
                        .collect::<Vec<_>>(),
                    spoken
                );
                break;
            }
            Event::Closed(e) => panic!("{e}"),
            _ => {}
        }
    }
    let other = Link::open(
        Endpoint::parse(&server.addr.to_string()).unwrap(),
        Request::Enter {
            version: PROTOCOL,
            create: Some(Mode::Host),
            code: "Other".into(),
            name: "Pigeon".into(),
            avatar: 0,
            login: None,
        },
    )
    .unwrap();
    loop {
        assert!(start.elapsed() < Duration::from_secs(16));
        match event(&other) {
            Event::Welcome { history, .. } => {
                assert!(
                    history
                        .iter()
                        .all(|m| !matches!(m.kind, LogKind::Chat { .. }))
                );
                break;
            }
            Event::Closed(e) => panic!("{e}"),
            _ => {}
        }
    }
}

#[test]
fn live_room_lookup_play_relay_and_expiry() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
        .unwrap()
        .background()
        .unwrap();
    let addr = server.addr;
    let mut a = Peer::join(addr, true);
    assert_eq!(a.room.code, "TEST006");
    let dup = connect(addr, true);
    assert!(matches!(event(&dup),Event::Closed(s) if s.contains("占用")));
    let mut b = Peer::join(addr, false);
    a.wait(|r| r.members.len() == 2);
    assert_ne!(a.id, b.id);
    let aa = Cache::new(&root.path().join("a")).unwrap();
    let bb = Cache::new(&root.path().join("b")).unwrap();
    let pick = a.catalog[0].clone();
    a.send(Action::Choose(pick.clone()));
    a.wait(|r| r.revision == 1);
    b.wait(|r| r.revision == 1);
    let ma = aa.download(&a.access, &pick, 1, |_| true).unwrap();
    let mb = bb.download(&b.access, &pick, 1, |_| true).unwrap();
    assert_eq!(ma.fingerprint, mb.fingerprint);
    assert!(bb.lookup(&pick, vec![]).unwrap().is_some());
    let notes = ma.local.load(&ma.fingerprint, false).unwrap().stats().total;
    assert_eq!(notes, 16);
    for p in [&a, &b] {
        p.send(Action::Ready {
            fingerprint: ma.fingerprint.clone(),
            notes,
            length_ms: 12000,
        });
    }
    a.wait(Room::ready);
    let before = |peer: &Peer| super::Session {
        me: peer.id,
        room: peer.room.clone(),
        ..Default::default()
    };
    let mut host = before(&a);
    let mut guest = before(&b);
    a.send(Action::Start);
    a.wait(|r| r.round == 1);
    b.wait(|r| r.round == 1);
    assert_eq!(a.room.phase, b.room.phase);
    for (session, peer) in [(&mut host, &a), (&mut guest, &b)] {
        assert!(session.starts_round(&peer.room));
        session.room = peer.room.clone();
        assert!(!session.starts_round(&peer.room));
    }
    sleep(Duration::from_millis(390));
    a.send(Action::Finish(Score {
        perfect: notes,
        max_combo: notes,
        ..Score::default()
    }));
    b.send(Action::Finish(Score {
        miss: notes,
        ..Score::default()
    }));
    b.wait(|r| r.phase == Phase::Results);
    assert_eq!(b.room.rank(b.id), Some(2));
    assert_eq!(b.room.picker, b.id);
    b.send(Action::Back);
    b.wait(|r| r.phase == Phase::Lobby);
    let offer = bb.offer(mb.local).unwrap();
    assert!(matches!(offer.pick.source, Source::Custom(_)));
    b.send(Action::Upload(offer.pick.clone()));
    b.wait(|r| r.upload.is_some());
    let id = b.room.upload.unwrap().id;
    super::media::upload(&b.access, id, offer.file.as_ref().unwrap()).unwrap();
    a.wait(|r| {
        r.pick
            .as_ref()
            .is_some_and(|p| matches!(p.source, Source::Custom(_)))
    });
    let current = a.room.revision;
    let old = b.access.clone();
    drop(b.link);
    a.wait(|r| r.members.len() == 1);
    assert!(bb.download(&old, &offer.pick, current, |_| true).is_err());
    let relay = aa
        .download(&a.access, &offer.pick, current, |_| true)
        .unwrap();
    assert_eq!(ma.fingerprint, relay.fingerprint);
    let path = relay.local.song.audio.clone();
    assert!(std::path::Path::new(&path).is_file());
    a.send(Action::Choose(pick));
    a.wait(|r| r.revision > current);
    assert!(
        aa.download(&a.access, &offer.pick, current, |_| true)
            .is_err()
    );
    drop(aa);
    assert!(!std::path::Path::new(&path).is_file());
}

#[test]
fn resting_player_can_rejoin_a_later_round() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
        .unwrap()
        .background()
        .unwrap();
    let mut a = Peer::join(server.addr, true);
    let mut b = Peer::join(server.addr, false);
    let mut c = Peer::join(server.addr, false);
    let c_id = c.id;
    a.wait(|r| r.members.len() == 3);
    let pick = a.catalog[0].clone();
    a.send(Action::Choose(pick.clone()));
    a.wait(|r| r.revision == 1);
    b.wait(|r| r.revision == 1);
    c.wait(|r| r.revision == 1);
    let cache = Cache::new(&root.path().join("cache")).unwrap();
    let media = cache.download(&a.access, &pick, 1, |_| true).unwrap();
    let notes = media
        .local
        .load(&media.fingerprint, false)
        .unwrap()
        .stats()
        .total;
    let fingerprint = media.fingerprint.clone();
    let full = Score {
        perfect: notes,
        max_combo: notes,
        ..Score::default()
    };
    let ready = Action::Ready {
        fingerprint: fingerprint.clone(),
        notes,
        length_ms: 12000,
    };
    // C rests before the first round; A and B play while C watches.
    c.send(Action::Status(Status::Rest));
    a.wait(|r| r.member(c_id).is_some_and(|m| m.status == Status::Rest));
    for p in [&a, &b] {
        p.send(ready.clone());
    }
    a.wait(Room::ready);
    a.send(Action::Start);
    a.wait(|r| r.round == 1);
    b.wait(|r| r.round == 1);
    c.wait(|r| r.round == 1);
    assert!(!a.room.member(c_id).unwrap().playing);
    sleep(Duration::from_millis(400));
    for p in [&a, &b] {
        p.send(Action::Finish(full));
    }
    a.wait(|r| r.round == 1 && r.phase == Phase::Results);
    b.wait(|r| r.round == 1 && r.phase == Phase::Results);
    c.wait(|r| r.round == 1 && r.phase == Phase::Results);
    // Resting members can rejoin the next round: leave the break, then agree.
    assert!(matches!(a.room.member(c_id).unwrap().status, Status::Rest));
    c.send(Action::Status(Status::Idle));
    c.wait(|r| r.member(c_id).is_some_and(|m| m.status == Status::Idle));
    for p in [&a, &b, &c] {
        p.send(ready.clone());
    }
    a.wait(|r| r.round == 2);
    b.wait(|r| r.round == 2);
    c.wait(|r| r.round == 2);
    assert!(a.room.member(c_id).unwrap().playing);
    sleep(Duration::from_millis(400));
    for p in [&a, &b, &c] {
        p.send(Action::Finish(full));
    }
    a.wait(|r| r.round == 2 && r.phase == Phase::Results);
    a.send(Action::Back);
    a.wait(|r| r.phase == Phase::Lobby);
    assert!(a.room.pick.is_none());
}

#[test]
fn phira_reference_has_no_relay_file() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
        .unwrap()
        .background()
        .unwrap();
    let mut a = Peer::join(server.addr, true);
    let cache = Cache::new(&root.path().join("cache")).unwrap();
    let mut media = cache
        .download(&a.access, &a.catalog[1], 0, |_| true)
        .unwrap();
    let notes = media
        .local
        .load(&media.fingerprint, false)
        .unwrap()
        .stats()
        .total;
    assert_eq!(notes, 60);
    media.local.song.id = "Phira.12345".into();
    media.local.song.chapter = crate::phira::CHAPTER.into();
    let offer = cache.offer(media.local.clone()).unwrap();
    assert!(offer.file.is_none());
    assert_eq!(offer.pick.source, Source::Phira(12345));
    a.send(Action::Choose(offer.pick.clone()));
    a.wait(|r| r.revision > 0);
    let b = Peer::join(server.addr, false);
    assert_eq!(b.room.pick, Some(offer.pick.clone()));
    assert!(
        cache
            .lookup(&offer.pick, vec![media.local])
            .unwrap()
            .is_some()
    );
    assert!(b.room.upload.is_none());
}

#[test]
fn temporary_payload_expires_at_finish_not_at_disconnect() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
        .unwrap()
        .background()
        .unwrap();
    let mut host = Peer::join(server.addr, true);
    let mut guest = Peer::join(server.addr, false);
    let pick = host.catalog[0].clone();
    host.send(Action::Choose(pick.clone()));
    host.wait(|r| r.revision > 0);
    guest.wait(|r| r.revision > 0);
    let original_cache = Cache::new(&root.path().join("host")).unwrap();
    let original = original_cache
        .download(&host.access, &pick, 0, |_| true)
        .unwrap();
    let offer = original_cache.offer(original.local.clone()).unwrap();
    host.send(Action::Upload(offer.pick.clone()));
    host.wait(|r| r.upload.is_some());
    super::media::upload(
        &host.access,
        host.room.upload.as_ref().unwrap().id,
        offer.file.as_ref().unwrap(),
    )
    .unwrap();
    guest.wait(|r| r.revision > 1);
    let cache = Cache::new(&root.path().join("guest")).unwrap();
    let get = |cache: &Cache| {
        cache
            .download(&guest.access, &offer.pick, guest.room.revision, |_| true)
            .unwrap()
    };
    let media = get(&cache);
    let cover = std::path::PathBuf::from(&media.local.song.cover);
    let audio = std::path::PathBuf::from(&media.local.song.audio);
    let chart = std::path::PathBuf::from(&media.local.song.charts[0].path);
    assert!(chart.is_file() && audio.is_file() && cover.is_file());
    let mut session = super::Session {
        room: guest.room.clone(),
        cache: Some(cache),
        media: Some(media),
        ..Default::default()
    };
    session.played_files();
    assert!(!chart.exists() && !audio.exists() && cover.is_file());
    assert!(std::path::Path::new(&original.local.song.audio).is_file());
    assert!(session.media.is_none());
    let replay = get(session.cache.as_ref().unwrap());
    assert_eq!(original.fingerprint, replay.fingerprint);
    assert!(replay.local.load(&replay.fingerprint, false).is_ok());
    session.media = Some(replay);
    session.room.pick.as_mut().unwrap().source = Source::Phira(5);
    session.played_files();
    assert!(session.media.is_none() && cover.is_file());
    // Installed copies and Phira downloads are outside the temporary depot.
    let mut installed = original.clone();
    installed.temporary = false;
    installed.local.index = Some(1);
    session.media = Some(installed);
    session.played_files();
    assert!(session.media.is_some());
    let mut phira = original;
    phira.temporary = false;
    session.media = Some(phira);
    session.room.pick = None;
    session.played_files();
    assert!(session.media.is_some());
}

#[test]
#[ignore = "Requires the local split AssetsPacks and developer catalog"]
fn mounted_assets_match_installed_and_branch_tracks() {
    use std::path::Path;
    let root = tempfile::tempdir().unwrap();
    let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
        .unwrap()
        .mount(Path::new("dist/AssetsPacks"))
        .unwrap()
        .background()
        .unwrap();
    let mut host = Peer::join(server.addr, true);
    let mut guest = Peer::join(server.addr, false);
    let db = crate::data::Data::load().unwrap();
    let cache = Cache::new(&root.path().join("guest")).unwrap();
    let mut cases = Vec::new();
    for pick in &host.catalog {
        if let Source::Pack {
            song,
            chart,
            branch,
            ..
        } = &pick.source
        {
            if branch.is_some() && chart == "IN"
                || song.starts_with("Glaciaxion") && chart == "IN"
                || song.starts_with("NeverSayGoodbye") && pick.bytes > 40 * 1024 * 1024
                || chart == "LY"
                    && !cases
                        .iter()
                        .any(|p: &Pick| matches!(&p.source,Source::Pack{chart,..} if chart=="LY"))
            {
                cases.push(pick.clone());
            }
        }
    }
    assert!(
        cases.len() >= 9,
        "expected six Random branches, standard, legacy and oversized charts"
    );
    for original in cases {
        let previous = host.room.revision;
        host.send(Action::Choose(original.clone()));
        host.wait(|r| r.revision > previous);
        guest.wait(|r| r.revision > previous);
        let pick = host.room.pick.as_ref().unwrap();
        let Source::Pack {
            song,
            chart,
            branch,
            hash,
        } = &pick.source
        else {
            panic!()
        };
        assert!(digest_ok(hash));
        assert_eq!(guest.room.pick.as_ref(), Some(pick));
        let local = db
            .songs
            .iter()
            .enumerate()
            .find(|(_, s)| &s.id == song)
            .map(|(id, s)| {
                let diff = s.charts.iter().position(|c| c.key_name() == chart).unwrap();
                super::Local {
                    song: s.clone(),
                    diff,
                    branch: branch.map(usize::from),
                    index: Some(id),
                }
            });
        if let Some(candidate) = &local {
            // Some developer WAVs are transcoded in the installed pack.
            let dev = cache.offer(candidate.clone()).unwrap();
            let installed = cache.lookup(pick, vec![candidate.clone()]).unwrap();
            assert_eq!(
                installed.is_some(),
                dev.pick.fingerprint == pick.fingerprint
            );
        } else {
            assert!(cache.lookup(pick, vec![]).unwrap().is_none());
        }
        let media = cache
            .download(&guest.access, pick, guest.room.revision, |_| true)
            .unwrap();
        assert_eq!(media.fingerprint, pick.fingerprint);
        assert!(media.local.song.cover.is_empty());
        assert!(
            media
                .local
                .load(&media.fingerprint, false)
                .unwrap()
                .stats()
                .total
                > 0
        );
        if let Some(local) = local {
            let (c, _) = local.files().unwrap();
            assert!(
                std::fs::read(&c.path).unwrap()
                    == std::fs::read(&media.local.song.charts[0].path).unwrap()
            );
        }
        let mut same = media.local.clone();
        same.index = Some(0);
        assert!(
            cache
                .lookup(pick, vec![same])
                .unwrap()
                .unwrap()
                .local
                .index
                .is_some()
        );
        assert_eq!(media.local.song.charts[0].key_name(), chart);
        assert!(std::path::Path::new(&media.local.song.audio).is_file());
        assert!(super::media::preview(&guest.access, pick, guest.room.revision).is_err());
        eprintln!("PASS {song} {chart} {branch:?}   {} bytes", pick.bytes);
    }
}
