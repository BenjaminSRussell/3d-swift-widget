import simd

/// Original CPU gradient code from TransferFunctionGenerator (without the Metal texture).
enum LegacyTransferFunction {
    struct ControlPoint { var t: Float; var color: SIMD4<Float> }

    static func pixels(points: [ControlPoint], width: Int) -> [UInt8]? {
        let sortedPoints = points.sorted { $0.t < $1.t }
        guard !sortedPoints.isEmpty else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * 4)
        for i in 0..<width {
            let t = Float(i) / Float(width - 1)
            let color = sampleGradient(t: t, points: sortedPoints)
            let offset = i * 4
            pixels[offset] = UInt8(clamp(color.x * 255, 0, 255))
            pixels[offset+1] = UInt8(clamp(color.y * 255, 0, 255))
            pixels[offset+2] = UInt8(clamp(color.z * 255, 0, 255))
            pixels[offset+3] = UInt8(clamp(color.w * 255, 0, 255))
        }
        return pixels
    }
    private static func sampleGradient(t: Float, points: [ControlPoint]) -> SIMD4<Float> {
        // Handle edges
        if t <= points.first!.t { return points.first!.color }
        if t >= points.last!.t { return points.last!.color }
        
        // Find segment
        for i in 0..<(points.count - 1) {
            let p0 = points[i]
            let p1 = points[i+1]
            if t >= p0.t && t <= p1.t {
                let localT = (t - p0.t) / (p1.t - p0.t)
                return mix(p0.color, p1.color, t: localT)
            }
        }
        return SIMD4<Float>(0,0,0,1)
    }
    
    private static func mix(_ a: SIMD4<Float>, _ b: SIMD4<Float>, t: Float) -> SIMD4<Float> {
        return a * (1 - t) + b * t
    }
    
    private static func clamp(_ v: Float, _ minV: Float, _ maxV: Float) -> Float {
        return min(max(v, minV), maxV)
    }
}

