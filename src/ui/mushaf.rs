//! The Medina mushaf's own font (KFGQPC Hafs, unchanged), loaded from the
//! program itself, so nothing is installed on the PC.

use std::cell::OnceCell;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection1,
    IDWriteTextFormat,
};
use windows::core::{HSTRING, Interface, Result, w};

static FONT: &[u8] = include_bytes!("../../res/fonts/UthmanicHafs.ttf");

thread_local! {
    static LOADED: OnceCell<Option<(IDWriteFontCollection1, HSTRING)>> = const { OnceCell::new() };
}

fn load(dwrite: &IDWriteFactory) -> Result<(IDWriteFontCollection1, HSTRING)> {
    unsafe {
        let factory: IDWriteFactory5 = dwrite.cast()?;
        let loader = factory.CreateInMemoryFontFileLoader()?;
        factory.RegisterFontFileLoader(&loader)?;
        let file = loader.CreateInMemoryFontFileReference(&factory, FONT.as_ptr().cast(), FONT.len() as u32, None)?;
        let builder = factory.CreateFontSetBuilder()?;
        builder.AddFontFile(&file)?;
        let fonts = factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;
        let names = fonts.GetFontFamily(0)?.GetFamilyNames()?;
        let mut name = vec![0u16; names.GetStringLength(0)? as usize + 1];
        names.GetString(0, &mut name)?;
        name.pop();
        Ok((fonts, HSTRING::from_wide(&name)))
    }
}

/// Centred, right to left, wrapped; `None` when the font can't be loaded.
pub fn format(dwrite: &IDWriteFactory, size: f32) -> Option<IDWriteTextFormat> {
    LOADED.with(|loaded| {
        let (fonts, name) = loaded
            .get_or_init(|| load(dwrite).inspect_err(|e| crate::log::debug(&format!("mushaf font: {e}"))).ok())
            .as_ref()?;
        unsafe {
            let f = dwrite
                .CreateTextFormat(name, fonts, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ar-SA"))
                .ok()?;
            f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT).ok()?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER).ok()?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR).ok()?;
            Some(f)
        }
    })
}
