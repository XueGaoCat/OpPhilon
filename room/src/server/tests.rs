use super::*;
fn game()->Game{
    let mut game=Game::new("1234".to_string(),Mode::Rotate);
    for name in ["A","B","C","D"]{game.join(name.into(),0).unwrap();}
    game
}
fn pick()->Pick{
    Pick{source:Source::Phira(27),title:"test".into(),composer:"A".into(),difficulty:"IN".into(),level:12.,
        fingerprint:"b".repeat(64),bytes:0}
}
fn ready()->Action{Action::Ready{fingerprint:"b".repeat(64),notes:1000,length_ms:21000}}
fn act(g:&mut Game,id:Id,a:Action,now:u64)->Result<(),&'static str>{g.act(id,g.room.revision,g.room.round,a,now)}
fn play(g:&mut Game){begin_at(g,1);}
fn begin_at(g:&mut Game,now:u64){
    let picker=g.room.picker;
    act(g,picker,Action::Choose(pick()),now).unwrap();
    for i in 1..5{act(g,i,ready(),now).unwrap();}
    act(g,1,Action::Start,now).unwrap();
}
fn finish(g:&mut Game,now:u64){
    let score=Score{perfect:1000,max_combo:1000,..Score::default()};
    for i in 1..5{act(g,i,Action::Finish(score),now).unwrap();}
    assert_eq!(g.room.phase,Phase::Results);
}
#[test]
fn manual_code_and_limit(){
    assert_eq!(room_code("  Op 93_4-z ").unwrap(),"OP93_4-Z");
    for s in ["", "A B C", "A+BCC", "////", "1234567890123", "测试联机"]{assert!(room_code(s).is_err());}
    assert!(game().join("E".into(),1).is_err());
}
#[test]
fn rotation_is_not_a_sort_and_rematch_is_not_a_turn(){
    let mut g=game();
    assert!(act(&mut g,3,Action::Choose(pick()),0).is_err());
    play(&mut g);
    assert_eq!(g.room.phase,Phase::Playing{start_ms:351});
    assert!(act(&mut g,1,Action::Pass,0).is_err());
    finish(&mut g,22000);
    assert_eq!(g.room.picker,2);
    for i in 1..=4{act(&mut g,i,ready(),23000).unwrap();}
    assert_eq!(g.room.round,2);
    finish(&mut g,45000);
    assert_eq!(g.room.picker,2);
    act(&mut g,4,Action::Back,46000).unwrap();
    assert!(g.room.pick.is_none());
    assert!(act(&mut g,1,Action::Choose(pick()),46000).is_err());
    begin_at(&mut g,47000);
    finish(&mut g,71000);
    assert_eq!(g.room.picker,3);
    assert!(g.tick(92000));
    assert_eq!(g.room.phase,Phase::Lobby);
}
#[test]
fn skip_rest_leave_rejoin_and_transfer(){
    let mut g=game();
    act(&mut g,2,Action::Status(Status::Rest),1).unwrap();
    act(&mut g,1,Action::Pass,2).unwrap();
    assert_eq!(g.room.picker,3);
    act(&mut g,1,Action::Transfer(4),3).unwrap();
    assert_eq!((g.room.host,g.room.picker),(4,3));
    g.leave(3,5);
    assert_eq!(g.room.picker,4);
    g.leave(4,6);
    assert_eq!((g.room.host,g.room.picker),(1,1));
    assert!(act(&mut g,1,Action::Status(Status::Rest),7).is_err());
    assert_eq!(g.join("B".into(),0).unwrap(),5);
    act(&mut g,1,Action::Pass,10).unwrap();
    assert_eq!(g.room.picker,5);
    act(&mut g,1,Action::Mode(Mode::Host),11).unwrap();
    assert_eq!(g.room.picker,1);
}
#[test]
fn stale_upload_and_ready_are_inert(){
    let mut g=game();
    act(&mut g,1,Action::Choose(pick()),0).unwrap();
    let old=g.room.revision;
    act(&mut g,2,ready(),0).unwrap();
    let mut pack=pick();
    pack.source=Source::Custom("f".repeat(64));pack.bytes=1000;
    act(&mut g,1,Action::Upload(pack.clone()),0).unwrap();
    act(&mut g,1,Action::CancelUpload,0).unwrap();
    assert!(g.commit(1,1).is_err());
    assert_eq!(g.room.member(2).unwrap().status,Status::Ready);
    act(&mut g,1,Action::Upload(pack.clone()),0).unwrap();
    g.commit(1,2).unwrap();
    assert_eq!(g.room.member(2).unwrap().status,Status::Idle);
    assert!(g.act(2,old,0,ready(),1).is_err());
    assert!(act(&mut g,2,Action::Ready{fingerprint:"f".repeat(64),notes:1000,length_ms:1000},1).is_err());
    g.leave(1,1);
    assert_eq!(g.room.pick,Some(pack));
    assert_eq!(g.room.host,2);
}
#[test]
fn start_requires_connected_and_matching_players(){
    let mut g=game();
    act(&mut g,1,Action::Choose(pick()),0).unwrap();
    for i in 1..=4{act(&mut g,i,ready(),0).unwrap();}
    assert!(act(&mut g,3,Action::Start,0).is_err());
    g.connected(3,false);
    assert!(act(&mut g,1,Action::Start,0).is_err());
    g.connected(3,true);
    assert!(act(&mut g,1,Action::Start,0).is_err());
    act(&mut g,3,Action::Status(Status::Rest),0).unwrap();
    act(&mut g,1,Action::Start,0).unwrap();
    assert!(act(&mut g,3,Action::Forfeit,1000).is_err());
    assert!(!g.tick(40000));
    assert!(g.tick(43000));
    assert!(g.room.members.iter().filter(|p|p.playing).all(|p|p.dnf));
}
#[test]
fn scores_are_recomputed_ties_and_invalid_claims(){
    let mut g=game();play(&mut g);
    let mut a=Score{perfect:994,good:6,max_combo:1000,..Score::default()};
    let b=Score{perfect:990,good:10,max_combo:1000,..Score::default()};
    assert_eq!((a.points(1000),b.points(1000)),(998110,996850));
    act(&mut g,1,Action::Finish(a),22000).unwrap();
    act(&mut g,1,Action::Finish(a),22000).unwrap();
    assert!(act(&mut g,1,Action::Finish(b),22000).is_err());
    act(&mut g,2,Action::Finish(a),22000).unwrap();
    a.bad=u32::MAX;
    assert!(act(&mut g,3,Action::Finish(a),22000).is_err());
    act(&mut g,3,Action::Finish(b),22000).unwrap();
    act(&mut g,4,Action::Forfeit,22000).unwrap();
    assert_eq!([1,2,3,4].map(|i|g.room.rank(i)),[Some(1),Some(1),Some(3),None]);
}
#[test]
fn builtins_are_reproducible_and_portable(){
    let dir=tempfile::tempdir().unwrap();
    let scratch=dir.path().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let one=catalog::load(dir.path(),&scratch).unwrap();
    let two=catalog::load(dir.path(),&scratch).unwrap();
    assert_eq!(one.len(),2);
    for (a,b) in one.iter().zip(two.iter()){
        assert!(a.pick.valid());
        assert_eq!(a.pick,b.pick);
        assert!(a.path.is_file());
        // Built-in drills must live in the caller's scratch directory.
        assert!(a.path.starts_with(&scratch),"{:?}",a.path);
    }
}
