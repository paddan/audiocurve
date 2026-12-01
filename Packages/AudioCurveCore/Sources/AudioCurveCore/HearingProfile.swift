import Foundation

public enum ProfileValidationError: Error, Equatable {
    case tooFewPoints(Ear)
    case unsortedOrDuplicateFrequencies(Ear)
    case nonStandardFrequency(Ear, Double)
    case thresholdOutOfRange(Ear, frequencyHz: Double)
    case wrongTrimCount(Ear)
    case trimOutOfRange(Ear, band: Int)
    case wrongCompressionCount(Ear)
    case compressionOutOfRange(Ear, band: Int)
}

public struct HearingProfile: Codable, Equatable, Sendable {
    public var left: Audiogram
    public var right: Audiogram
    /// Per-band trim in dB, 12 values, range ±20.
    public var leftTrimDB: [Double]
    public var rightTrimDB: [Double]
    /// Per-band adjustment of the speech compression in percent, 12 values, range ±100
    /// (see `FittingRule.bands`). Left out of saved data while it is 0 everywhere, as in older versions.
    public var leftCompression: [Double]
    public var rightCompression: [Double]

    public init(left: Audiogram, right: Audiogram, leftTrimDB: [Double], rightTrimDB: [Double],
                leftCompression: [Double] = Self.zeros, rightCompression: [Double] = Self.zeros) {
        self.left = left
        self.right = right
        self.leftTrimDB = leftTrimDB
        self.rightTrimDB = rightTrimDB
        self.leftCompression = leftCompression
        self.rightCompression = rightCompression
    }

    public static let zeros = Array(repeating: 0.0, count: Bands.count)

    private enum CodingKeys: String, CodingKey {
        case left, right, leftTrimDB, rightTrimDB, leftCompression, rightCompression
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        left = try c.decode(Audiogram.self, forKey: .left)
        right = try c.decode(Audiogram.self, forKey: .right)
        leftTrimDB = try c.decode([Double].self, forKey: .leftTrimDB)
        rightTrimDB = try c.decode([Double].self, forKey: .rightTrimDB)
        leftCompression = try c.decodeIfPresent([Double].self, forKey: .leftCompression) ?? Self.zeros
        rightCompression = try c.decodeIfPresent([Double].self, forKey: .rightCompression) ?? Self.zeros
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(left, forKey: .left)
        try c.encode(right, forKey: .right)
        try c.encode(leftTrimDB, forKey: .leftTrimDB)
        try c.encode(rightTrimDB, forKey: .rightTrimDB)
        if leftCompression != Self.zeros { try c.encode(leftCompression, forKey: .leftCompression) }
        if rightCompression != Self.zeros { try c.encode(rightCompression, forKey: .rightCompression) }
    }

    /// Normal hearing: 0 dB HL at all standard frequencies for both ears, no trim.
    public static func flat() -> HearingProfile {
        let points = Audiogram.standardFrequencies.map { AudiogramPoint(frequencyHz: $0, thresholdDBHL: 0) }
        let zeros = Array(repeating: 0.0, count: Bands.count)
        return HearingProfile(left: Audiogram(points: points), right: Audiogram(points: points),
                              leftTrimDB: zeros, rightTrimDB: zeros)
    }

    public func audiogram(_ ear: Ear) -> Audiogram {
        switch ear {
        case .left: left
        case .right: right
        }
    }

    public mutating func setAudiogram(_ a: Audiogram, for ear: Ear) {
        switch ear {
        case .left: left = a
        case .right: right = a
        }
    }

    public func trim(_ ear: Ear) -> [Double] {
        switch ear {
        case .left: leftTrimDB
        case .right: rightTrimDB
        }
    }

    public mutating func setTrim(_ t: [Double], for ear: Ear) {
        switch ear {
        case .left: leftTrimDB = t
        case .right: rightTrimDB = t
        }
    }

    public func compression(_ ear: Ear) -> [Double] {
        switch ear {
        case .left: leftCompression
        case .right: rightCompression
        }
    }

    public mutating func setCompression(_ c: [Double], for ear: Ear) {
        switch ear {
        case .left: leftCompression = c
        case .right: rightCompression = c
        }
    }

    public func validate() throws(ProfileValidationError) {
        try Self.validate(audiogram: left, trim: leftTrimDB, ear: .left)
        try Self.validate(audiogram: right, trim: rightTrimDB, ear: .right)
        try Self.validate(compression: leftCompression, ear: .left)
        try Self.validate(compression: rightCompression, ear: .right)
    }

    private static func validate(compression c: [Double], ear: Ear) throws(ProfileValidationError) {
        if c.count != Bands.count { throw .wrongCompressionCount(ear) }
        for (band, v) in c.enumerated() where !(v >= -100 && v <= 100) {
            throw .compressionOutOfRange(ear, band: band)
        }
    }

    private static func validate(audiogram a: Audiogram, trim: [Double], ear: Ear) throws(ProfileValidationError) {
        if a.points.count < 4 { throw .tooFewPoints(ear) }
        for i in 1..<a.points.count where !(a.points[i].frequencyHz > a.points[i - 1].frequencyHz) {
            throw .unsortedOrDuplicateFrequencies(ear)
        }
        for p in a.points {
            if !Audiogram.standardFrequencies.contains(p.frequencyHz) {
                throw .nonStandardFrequency(ear, p.frequencyHz)
            }
            if !(p.thresholdDBHL >= -10 && p.thresholdDBHL <= 120) {
                throw .thresholdOutOfRange(ear, frequencyHz: p.frequencyHz)
            }
        }
        if trim.count != Bands.count { throw .wrongTrimCount(ear) }
        for (band, t) in trim.enumerated() where !(t >= -20 && t <= 20) {
            throw .trimOutOfRange(ear, band: band)
        }
    }
}
