use cnc_deps::*;
fn main() {
    let dir = std::env::temp_dir().join("probe-mix2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let nested = cnc_mix::create(&dir.join("n.mix"), &[("DEEP.SHP".into(), vec![0u8,0,4,0,4,0,1,0, 0u8,16])]).unwrap();
    let nested_bytes = std::fs::read(dir.join("n.mix")).unwrap();
    let ini = b"[Sounds]\nintro=INTROVQA\nboom=SOUND1\ntank=TANK1\npic=PCXPIC\n";
    let outer = &[("GAME.INI".to_string(), ini.to_vec()), ("TANK1.SHP".to_string(), vec![0u8,0,4,0,4,0,1,0, 0u8,16]), ("SOUND1.AUD".to_string(), vec![1u8,0,0x22,0x56,4,0,0,0,99,0,0,0,0,0,0,0]), ("INTROVQA.VQA".to_string(), b"VQA1\xff\xff".to_vec()), ("PCXPIC.PCX".to_string(), vec![0x0A,5,1,8,0,0,0,0,15,0,15,0]), ("UNIT.PAL".to_string(), vec![0u8;768]), ("NESTED.MIX".to_string(), nested_bytes)];
    cnc_mix::create(&dir.join("OUTER.MIX"), outer).unwrap();
    let g = scan_root(&dir, &ScanOptions::default()).unwrap();
    for n in &g.nodes { println!("{:?} {} :: {}", n.kind, n.label, n.detail); }
}
