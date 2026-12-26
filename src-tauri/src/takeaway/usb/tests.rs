use super::*;

fn frame(bytes: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 16 + 27];
    let len = (27 + bytes.len() as u32).to_le_bytes();
    v[8..12].copy_from_slice(&len);
    v[12..16].copy_from_slice(&len);
    v[16] = 27;
    v[33] = 2;
    v[35] = 9;
    v[37] = 1;
    v[38] = 3;
    v[39..43].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    v.extend_from_slice(bytes);
    v
}

#[tokio::test]
async fn reads_only_matching_usb_bulk_output() {
    let mut h = [0u8; 24];
    h[..8].copy_from_slice(&[212, 195, 178, 161, 2, 0, 4, 0]);
    h[16..20].copy_from_slice(&65535u32.to_le_bytes());
    assert!(header(&mut h.as_slice()).await.is_err());
    h[20] = 249;
    let snap = header(&mut h.as_slice()).await.expect("pcap");
    let mut bytes = frame(b"example");
    assert!(
        matches!(record(&mut bytes.as_slice(),2,9,snap).await,Ok(Record::Write(v)) if v==b"example")
    );
    assert!(record(&mut bytes.as_slice(), 2, 8, snap).await.is_err());
    assert!(record(&mut bytes.as_slice(), 1, 9, snap).await.is_err());
    bytes[37] = 129;
    assert!(matches!(
        record(&mut bytes.as_slice(), 2, 9, snap).await,
        Ok(Record::Ignore)
    ));
    bytes[12] = 0;
    assert!(record(&mut bytes.as_slice(), 2, 9, snap).await.is_err());
    let mut failed = frame(b"");
    failed[32] = 1;
    failed[26] = 1;
    assert!(matches!(
        record(&mut failed.as_slice(), 2, 9, snap).await,
        Ok(Record::Failed)
    ));
}

#[tokio::test]
#[ignore = "requires a connected Gprinter and USBPcap"]
async fn matches_installed_device_without_starting_capture() {
    let selected = crate::printer::installed()
        .into_iter()
        .find(|p| p.usb && p.id.to_ascii_lowercase().contains("vid_6868&pid_0200"))
        .expect("Gprinter")
        .id;
    let device = locate(&selected).await.expect("Windows USB location");
    filter(&tool().expect("USBPcapCMD"), &device)
        .await
        .expect("USBPcap interface");
    assert!(device == locate(&selected).await.expect("same device"));
}
