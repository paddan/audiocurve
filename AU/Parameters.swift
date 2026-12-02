import AudioToolbox
import AudioCurveCore

public enum ParamAddress: AUParameterAddress {
    case strength = 0, mpo = 1, outputGain = 2, mode = 3, compression = 4, limiter = 5, inputGain = 6, tone = 7,
         softenS = 8

    var identifier: String {
        switch self {
        case .strength: "strength"
        case .mpo: "mpo"
        case .outputGain: "outputGain"
        case .mode: "mode"
        case .compression: "compression"
        case .limiter: "limiter"
        case .inputGain: "inputGain"
        case .tone: "tone"
        case .softenS: "softenS"
        }
    }

    /// One of the level controls remembered per output (`LevelSettings`).
    static var levels: [ParamAddress] { [.strength, .inputGain, .outputGain, .tone, .mpo, .softenS] }

    var isLevel: Bool { Self.levels.contains(self) }
}

/// Plain values behind the parameter tree. Strength is a percentage (0...100).
struct ParamValues: Sendable {
    var strength: Double = 50
    var mpo: Double = -3
    var outputGain: Double = 0
    var mode: Int = 2 // Auto
    /// 1 = on, 0 = off (lab switches).
    var compression: Int = 1
    var limiter: Int = 1
    var inputGain: Double = 0
    /// Clear to Warm, a percentage (0...100). Absent in 2.0 states, so it stays 0 there.
    var tone: Double = 0
    /// Softens S sounds in speech, a percentage (0...100). Absent in older states, so it stays 0 there.
    var softenS: Double = 0

    subscript(a: ParamAddress) -> Double {
        get {
            switch a {
            case .strength: strength
            case .mpo: mpo
            case .outputGain: outputGain
            case .mode: Double(mode)
            case .compression: Double(compression)
            case .limiter: Double(limiter)
            case .inputGain: inputGain
            case .tone: tone
            case .softenS: softenS
            }
        }
        set {
            switch a {
            case .strength: strength = newValue
            case .mpo: mpo = newValue
            case .outputGain: outputGain = newValue
            case .mode: mode = Int(newValue.rounded())
            case .compression: compression = newValue >= 0.5 ? 1 : 0
            case .limiter: limiter = newValue >= 0.5 ? 1 : 0
            case .inputGain: inputGain = newValue
            case .tone: tone = newValue
            case .softenS: softenS = newValue
            }
        }
    }

    /// The level controls remembered per output; strength and tone stay percentages.
    var levels: LevelSettings {
        LevelSettings(strength: strength, inputGainDB: inputGain, outputGainDB: outputGain, tone: tone, mpoDBFS: mpo,
                      softenS: softenS)
    }

    mutating func apply(_ l: LevelSettings) {
        strength = l.strength
        inputGain = l.inputGainDB
        outputGain = l.outputGainDB
        tone = l.tone
        mpo = l.mpoDBFS
        softenS = l.softenS
    }
}

enum Parameters {
    static func makeTree() -> AUParameterTree {
        let d = ParamValues()
        let strength = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.strength.identifier, name: String(localized: "Strength", comment: "Parameter name: how much of the prescribed gain is applied"),
            address: ParamAddress.strength.rawValue, min: 0, max: 100, unit: .percent,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        strength.value = AUValue(d.strength)
        let tone = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.tone.identifier, name: String(localized: "Tone", comment: "Parameter name: tonal balance of the fitting, from clear (0) to warm (100)"),
            address: ParamAddress.tone.rawValue, min: 0, max: 100, unit: .percent,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        tone.value = AUValue(d.tone)
        let softenS = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.softenS.identifier, name: String(localized: "Soften S", comment: "Slider and parameter name: softens S sounds in speech"),
            address: ParamAddress.softenS.rawValue, min: 0, max: 100, unit: .percent,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        softenS.value = AUValue(d.softenS)
        let mpo = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.mpo.identifier, name: String(localized: "Maximum output", comment: "Parameter name: MPO, the output ceiling in dBFS"),
            address: ParamAddress.mpo.rawValue, min: -20, max: -1, unit: .decibels,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        mpo.value = AUValue(d.mpo)
        let input = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.inputGain.identifier, name: String(localized: "Input level", comment: "Parameter name: gain before the bands"),
            address: ParamAddress.inputGain.rawValue, min: -30, max: 12, unit: .decibels,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        input.value = AUValue(d.inputGain)
        let gain = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.outputGain.identifier, name: String(localized: "Output level", comment: "Parameter name: output gain in dB"),
            address: ParamAddress.outputGain.rawValue, min: -48, max: 12, unit: .decibels,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        gain.value = AUValue(d.outputGain)
        let mode = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.mode.identifier, name: String(localized: "Mode", comment: "Parameter name: speech or music compression mode"),
            address: ParamAddress.mode.rawValue, min: 0, max: 2, unit: .indexed,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable],
            valueStrings: [String(localized: "Speech", comment: "Compression mode"),
                           String(localized: "Music", comment: "Compression mode"),
                           String(localized: "Auto", comment: "Compression mode: detect speech or music automatically")],
            dependentParameters: nil)
        mode.value = AUValue(d.mode)
        let compression = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.compression.identifier, name: String(localized: "Compression", comment: "Parameter name: compression on/off"),
            address: ParamAddress.compression.rawValue, min: 0, max: 1, unit: .boolean,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        compression.value = AUValue(d.compression)
        let limiter = AUParameterTree.createParameter(
            withIdentifier: ParamAddress.limiter.identifier, name: String(localized: "Limiter", comment: "Parameter name: safety limiter on/off"),
            address: ParamAddress.limiter.rawValue, min: 0, max: 1, unit: .boolean,
            unitName: nil, flags: [.flag_IsReadable, .flag_IsWritable], valueStrings: nil,
            dependentParameters: nil)
        limiter.value = AUValue(d.limiter)
        return AUParameterTree.createTree(withChildren: [strength, tone, mpo, gain, mode, compression, limiter, input, softenS])
    }
}
