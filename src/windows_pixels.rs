use crate::scope::Rect;
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use windows::{
    Graphics::DirectX::Direct3D11::{IDirect3DDevice, IDirect3DSurface},
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Resource, ID3D11Texture2D,
            },
            Dxgi::IDXGIDevice,
        },
        System::WinRT::Direct3D11::{
            CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
        },
    },
    core::Interface,
};

pub struct Readback {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    staging: Option<(u32, u32, ID3D11Resource)>,
}

impl Readback {
    pub fn open() -> Result<(Self, IDirect3DDevice)> {
        let mut device = None;
        let mut context = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.context("Windows did not create a graphics device")?;
        let dxgi = device.cast::<IDXGIDevice>()?;
        let winrt = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        Ok((
            Self {
                device,
                context: context.context("Windows did not create a graphics context")?,
                staging: None,
            },
            winrt,
        ))
    }

    pub fn pixels(&mut self, surface: &IDirect3DSurface, area: Rect) -> Result<RgbaImage> {
        let access = surface.cast::<IDirect3DDxgiInterfaceAccess>()?;
        let source = unsafe { access.GetInterface::<ID3D11Texture2D>()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut desc) };
        let x = u32::try_from(area.x)?;
        let y = u32::try_from(area.y)?;
        let right = x
            .checked_add(area.width)
            .context("Capture width overflow")?;
        let bottom = y
            .checked_add(area.height)
            .context("Capture height overflow")?;
        ensure!(
            right <= desc.Width && bottom <= desc.Height,
            "Capture pixels exceed the frame"
        );

        if self
            .staging
            .as_ref()
            .is_none_or(|(w, h, _)| (*w, *h) != (area.width, area.height))
        {
            desc.Width = area.width;
            desc.Height = area.height;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut staging = None;
            unsafe {
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut staging))?
            };
            let resource = staging
                .context("Windows did not create a readback texture")?
                .cast()?;
            self.staging = Some((area.width, area.height, resource));
        }
        let (_, _, staging) = self.staging.as_ref().context("Missing readback texture")?;
        let source = source.cast::<ID3D11Resource>()?;
        let crop = D3D11_BOX {
            left: x,
            top: y,
            right,
            bottom,
            front: 0,
            back: 1,
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let row_bytes = area.width as usize * 4;
        let mut pixels = vec![0; row_bytes * area.height as usize];
        unsafe {
            self.context
                .CopySubresourceRegion(staging, 0, 0, 0, 0, &source, 0, Some(&crop));
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData.cast::<u8>();
            if !base.is_null() && pitch >= row_bytes {
                for (i, row) in pixels.chunks_exact_mut(row_bytes).enumerate() {
                    row.copy_from_slice(std::slice::from_raw_parts(base.add(i * pitch), row_bytes));
                }
            }
            self.context.Unmap(staging, 0);
            ensure!(
                !base.is_null() && pitch >= row_bytes,
                "Windows returned invalid capture data"
            );
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        RgbaImage::from_raw(area.width, area.height, pixels).context("Invalid capture image size")
    }
}
