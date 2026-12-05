import Metal
import OmniRustCore
import OmniCore // For GPUContext
import simd

/// Phase 4.2: Transfer Function Texture
/// Generates a Gradient Texture used by shaders to map data values (0-1) to colors.
public final class TransferFunctionGenerator {
    
    public struct ControlPoint {
        public var t: Float // 0.0 to 1.0 (Value)
        public var color: SIMD4<Float> // RGBA
        
        public init(t: Float, color: SIMD4<Float>) {
            self.t = t
            self.color = color
        }
    }
    
    public static func generateTexture(points: [ControlPoint], width: Int = 256) -> MTLTexture? {
        // Sorting and gradient sampling run in the Rust core.
        let corePoints = points.map { OmniRustCore.ControlPoint(t: $0.t, r: $0.color.x, g: $0.color.y, b: $0.color.z, a: $0.color.w) }
        guard let pixels = gradientPixels(points: corePoints, width: UInt32(width)) else { return nil }

        // 4. Create Texture
        // 4. Create Texture
        let descriptor = MTLTextureDescriptor()
        descriptor.textureType = .type1D
        descriptor.pixelFormat = .rgba8Unorm
        descriptor.width = width
        descriptor.height = 1
        descriptor.depth = 1
        descriptor.mipmapLevelCount = 1
        descriptor.usage = .shaderRead
        
        guard let device = GPUContext.shared.device as? MTLDevice, // Assuming GPUContext accessible
              let texture = device.makeTexture(descriptor: descriptor) else { return nil }
        
        texture.replace(region: MTLRegionMake1D(0, width), mipmapLevel: 0, withBytes: [UInt8](pixels), bytesPerRow: width * 4)
        
        return texture
    }
}
