//! Embeds `assets/logo/windock.ico` directly into the Windows executable's `.rsrc` section
//! as an x86_64 PE-COFF object with zero external dependencies (`windres.exe` / `rc.exe` not required).

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let ico_path = PathBuf::from("assets/logo/windock.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed=build.rs");

    let ico = fs::read(&ico_path).expect("failed to read assets/logo/windock.ico");
    if ico.len() < 6 || u16::from_le_bytes([ico[0], ico[1]]) != 0 || u16::from_le_bytes([ico[2], ico[3]]) != 1 {
        panic!("invalid ICO header in {}", ico_path.display());
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(count > 0 && ico.len() >= 6 + count * 16, "truncated ICO directory");

    // Build GRPICONDIR (RT_GROUP_ICON #1) and collect RT_ICON payloads
    let mut grp = Vec::with_capacity(6 + count * 14);
    grp.extend_from_slice(&ico[0..6]);

    let mut payloads: Vec<Vec<u8>> = Vec::with_capacity(count + 1);
    for i in 0..count {
        let off = 6 + i * 16;
        let bytes_in_res = u32::from_le_bytes(ico[off + 8..off + 12].try_into().unwrap()) as usize;
        let img_off = u32::from_le_bytes(ico[off + 12..off + 16].try_into().unwrap()) as usize;
        assert!(img_off + bytes_in_res <= ico.len(), "ICO slice out of bounds");

        payloads.push(ico[img_off..img_off + bytes_in_res].to_vec());
        // GRPICONDIRENTRY copies first 12 bytes + 2-byte resource ID (1..=count)
        grp.extend_from_slice(&ico[off..off + 12]);
        grp.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }
    payloads.push(grp); // last payload is RT_GROUP_ICON #1

    // Build `.rsrc$02` raw data section (4-byte aligned blobs)
    let mut rsrc02: Vec<u8> = Vec::new();
    let mut payload_offsets: Vec<(u32, u32)> = Vec::with_capacity(payloads.len());
    for blob in &payloads {
        while rsrc02.len() % 4 != 0 {
            rsrc02.push(0);
        }
        let start = rsrc02.len() as u32;
        let len = blob.len() as u32;
        rsrc02.extend_from_slice(blob);
        payload_offsets.push((start, len));
    }

    // Build `.rsrc$01` directory tree + leaf entries + ADDR32NB relocations into `.rsrc$02`
    // Layout offsets inside `.rsrc$01`:
    //   Root dir: 16 + 2 * 8 = 32 bytes (types: 3 = RT_ICON, 14 = RT_GROUP_ICON, sorted ascending)
    //   RT_ICON name dir: 16 + count * 8 bytes
    //   RT_GROUP_ICON name dir: 16 + 1 * 8 = 24 bytes
    //   Lang dirs: (count + 1) * (16 + 8) = (count + 1) * 24 bytes
    //   Data entries: (count + 1) * 16 bytes
    let root_sz = 16 + 2 * 8;
    let icon_names_off = root_sz;
    let icon_names_sz = 16 + count * 8;
    let grp_names_off = icon_names_off + icon_names_sz;
    let grp_names_sz = 16 + 8;
    let lang_dirs_off = grp_names_off + grp_names_sz;
    let data_entries_off = lang_dirs_off + (count + 1) * 24;
    let rsrc01_len = data_entries_off + (count + 1) * 16;

    let mut rsrc01 = vec![0u8; rsrc01_len];
    let write_dir = |buf: &mut [u8], at: usize, id_entries: u16| {
        buf[at + 14..at + 16].copy_from_slice(&id_entries.to_le_bytes());
    };
    let write_entry = |buf: &mut [u8], at: usize, name_id: u32, offset_val: u32| {
        buf[at..at + 4].copy_from_slice(&name_id.to_le_bytes());
        buf[at + 4..at + 8].copy_from_slice(&offset_val.to_le_bytes());
    };

    // Root directory
    write_dir(&mut rsrc01, 0, 2);
    write_entry(&mut rsrc01, 16, 3, 0x8000_0000 | icon_names_off as u32); // RT_ICON = 3
    write_entry(&mut rsrc01, 24, 14, 0x8000_0000 | grp_names_off as u32); // RT_GROUP_ICON = 14

    // RT_ICON name directory (IDs 1..=count)
    write_dir(&mut rsrc01, icon_names_off, count as u16);
    for i in 0..count {
        let lang_off = lang_dirs_off + i * 24;
        write_entry(&mut rsrc01, icon_names_off + 16 + i * 8, (i + 1) as u32, 0x8000_0000 | lang_off as u32);
    }

    // RT_GROUP_ICON name directory (ID 1)
    write_dir(&mut rsrc01, grp_names_off, 1);
    let grp_lang_off = lang_dirs_off + count * 24;
    write_entry(&mut rsrc01, grp_names_off + 16, 1, 0x8000_0000 | grp_lang_off as u32);

    // Language directories + IMAGE_RESOURCE_DATA_ENTRY leaves + relocations
    let mut relocs: Vec<u8> = Vec::with_capacity((count + 1) * 10);
    for i in 0..=count {
        let lang_off = lang_dirs_off + i * 24;
        let data_off = data_entries_off + i * 16;
        write_dir(&mut rsrc01, lang_off, 1);
        write_entry(&mut rsrc01, lang_off + 16, 0x0409, data_off as u32);

        let (blob_off, blob_len) = payload_offsets[i];
        // OffsetToData field inside IMAGE_RESOURCE_DATA_ENTRY (offset within .rsrc$02; relocated via ADDR32NB)
        rsrc01[data_off..data_off + 4].copy_from_slice(&blob_off.to_le_bytes());
        rsrc01[data_off + 4..data_off + 8].copy_from_slice(&blob_len.to_le_bytes());

        // COFF relocation (10 bytes): VirtualAddress (u32), SymbolTableIndex (u32 = 0 -> .rsrc$02), Type (u16 = 3 -> IMAGE_REL_AMD64_ADDR32NB)
        relocs.extend_from_slice(&(data_off as u32).to_le_bytes());
        relocs.extend_from_slice(&0u32.to_le_bytes());
        relocs.extend_from_slice(&3u16.to_le_bytes());
    }

    // Assemble x86_64 COFF object file
    // Layout: 20-byte COFF header + 2 * 40-byte section headers + rsrc01 + relocs + rsrc02 + symbol table + string table
    let ptr_rsrc01 = 20 + 2 * 40;
    let ptr_relocs = ptr_rsrc01 + rsrc01.len();
    let ptr_rsrc02 = ptr_relocs + relocs.len();
    let ptr_symtab = ptr_rsrc02 + rsrc02.len();

    let mut obj: Vec<u8> = Vec::with_capacity(ptr_symtab + 64);

    // IMAGE_FILE_HEADER (20 bytes)
    obj.extend_from_slice(&0x8664u16.to_le_bytes()); // Machine: AMD64
    obj.extend_from_slice(&2u16.to_le_bytes()); // NumberOfSections
    obj.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    obj.extend_from_slice(&(ptr_symtab as u32).to_le_bytes()); // PointerToSymbolTable
    obj.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    obj.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    obj.extend_from_slice(&0x0100u16.to_le_bytes()); // Characteristics: IMAGE_FILE_32BIT_MACHINE / standard obj

    // Section 1 header: `.rsrc$01`
    obj.extend_from_slice(b".rsrc$01");
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    obj.extend_from_slice(&(rsrc01.len() as u32).to_le_bytes()); // SizeOfRawData
    obj.extend_from_slice(&(ptr_rsrc01 as u32).to_le_bytes()); // PointerToRawData
    obj.extend_from_slice(&(ptr_relocs as u32).to_le_bytes()); // PointerToRelocations
    obj.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    obj.extend_from_slice(&((count + 1) as u16).to_le_bytes()); // NumberOfRelocations
    obj.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // CNT_INITIALIZED_DATA | MEM_READ

    // Section 2 header: `.rsrc$02`
    obj.extend_from_slice(b".rsrc$02");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(rsrc02.len() as u32).to_le_bytes());
    obj.extend_from_slice(&(ptr_rsrc02 as u32).to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes());

    // Section raw data & relocations
    obj.extend_from_slice(&rsrc01);
    obj.extend_from_slice(&relocs);
    obj.extend_from_slice(&rsrc02);

    // COFF Symbol 0: `.rsrc$02` (18 bytes)
    obj.extend_from_slice(b".rsrc$02"); // Name (8 bytes)
    obj.extend_from_slice(&0u32.to_le_bytes()); // Value
    obj.extend_from_slice(&2i16.to_le_bytes()); // SectionNumber (1-based: 2 = .rsrc$02)
    obj.extend_from_slice(&0u16.to_le_bytes()); // Type
    obj.push(3u8); // StorageClass: IMAGE_SYM_CLASS_STATIC
    obj.push(0u8); // NumberOfAuxSymbols

    // Empty COFF String Table (4-byte length = 4)
    obj.extend_from_slice(&4u32.to_le_bytes());

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let obj_path = out_dir.join("windock_icon.o");
    fs::write(&obj_path, obj).expect("failed to write windock_icon.o");
    println!("cargo:rustc-link-arg={}", obj_path.display());
}
