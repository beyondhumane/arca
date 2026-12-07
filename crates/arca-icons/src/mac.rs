use super::Icon;
use objc2::rc::autoreleasepool;
use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapFormat, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace,
    NSGraphicsContext, NSImageInterpolation, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;
use objc2_uniform_type_identifiers::{UTType, UTTypeData, UTTypeFolder};

pub fn lookup(name: &str, is_dir: bool, px: u32) -> Option<Icon> {
    if px == 0 || px > 256 {
        return None;
    }
    autoreleasepool(|_| draw(name, is_dir, px))
}

fn draw(name: &str, is_dir: bool, px: u32) -> Option<Icon> {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let by_extension = leaf
        .rsplit_once('.')
        .filter(|(_, ext)| !ext.is_empty() && ext.len() <= 16)
        .and_then(|(_, ext)| UTType::typeWithFilenameExtension(&NSString::from_str(ext)));
    // SAFETY: UTTypeFolder and UTTypeData are constant objects exported by the
    // UniformTypeIdentifiers framework, valid for the life of the process.
    let fallback: &UTType = unsafe {
        if is_dir {
            UTTypeFolder
        } else {
            UTTypeData
        }
    };
    let kind: &UTType = match (&by_extension, is_dir) {
        (Some(found), false) => found,
        _ => fallback,
    };
    let image = NSWorkspace::sharedWorkspace().iconForContentType(kind);

    let side = px as isize;
    // SAFETY: a null planes pointer asks AppKit to allocate and own the buffer;
    // the remaining arguments describe a plain 8-bit RGBA layout that AppKit
    // accepts. NSDeviceRGBColorSpace is a constant string from AppKit.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bitmapFormat_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            side,
            side,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            NSBitmapFormat(0),
            0,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    context.setImageInterpolation(NSImageInterpolation::High);
    let whole = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(px as f64, px as f64));
    let everything = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
    image.drawInRect_fromRect_operation_fraction(
        whole,
        everything,
        NSCompositingOperation::Copy,
        1.0,
    );
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();

    let data = rep.bitmapData();
    let stride = usize::try_from(rep.bytesPerRow()).ok()?;
    let width = px as usize;
    if data.is_null() || stride < width * 4 {
        return None;
    }
    // SAFETY: the rep allocated its own buffer of bytesPerRow * pixelsHigh
    // bytes, checked non-null above, and it stays alive while `rep` does.
    let bytes = unsafe { std::slice::from_raw_parts(data, stride * width) };
    let mut rgba = Vec::with_capacity(width * width * 4);
    for row in bytes.chunks_exact(stride) {
        for pixel in row[..width * 4].as_chunks::<4>().0 {
            let alpha = pixel[3];
            let straight = |c: u8| -> u8 {
                if alpha == 0 {
                    0
                } else {
                    ((c as u32 * 255 + alpha as u32 / 2) / alpha as u32).min(255) as u8
                }
            };
            rgba.extend([
                straight(pixel[0]),
                straight(pixel[1]),
                straight(pixel[2]),
                alpha,
            ]);
        }
    }
    rgba.iter()
        .skip(3)
        .step_by(4)
        .any(|a| *a > 0)
        .then_some(Icon {
            width: px,
            height: px,
            rgba,
        })
}
