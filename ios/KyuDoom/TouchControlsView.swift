import UIKit

/// kyu key codes (1-based positions in the KEY_NAMES table, see kyu_mobile.h).
enum KyuKey {
    static let up: Int32 = 1
    static let down: Int32 = 2
    static let left: Int32 = 3
    static let right: Int32 = 4
    static let w: Int32 = 5
    static let a: Int32 = 6
    static let s: Int32 = 7
    static let d: Int32 = 8
    static let e: Int32 = 9
    static let q: Int32 = 10
    static let r: Int32 = 11
    static let f: Int32 = 12
    static let m: Int32 = 13
    static let space: Int32 = 14
    static let enter: Int32 = 15
    static let esc: Int32 = 16
    static let tab: Int32 = 17
    static let shift: Int32 = 18
    static let one: Int32 = 21
    static let two: Int32 = 22
}

final class TouchButton: UIButton {
    let keyCode: Int32

    init(title: String, keyCode: Int32, fontSize: CGFloat) {
        self.keyCode = keyCode
        super.init(frame: .zero)
        setTitle(title, for: .normal)
        setTitleColor(.white, for: .normal)
        titleLabel?.font = .systemFont(ofSize: fontSize, weight: .bold)
        titleLabel?.adjustsFontSizeToFitWidth = true
        titleLabel?.minimumScaleFactor = 0.6
        backgroundColor = UIColor(white: 0.08, alpha: 0.45)
        layer.borderColor = UIColor(white: 1.0, alpha: 0.55).cgColor
        layer.borderWidth = 1.5
        layer.cornerRadius = 12
        layer.cornerCurve = .continuous
        isMultipleTouchEnabled = true
        isExclusiveTouch = false
        alpha = 0.9
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var isHighlighted: Bool {
        didSet {
            backgroundColor = isHighlighted
                ? UIColor(red: 0.85, green: 0.28, blue: 0.16, alpha: 0.75)
                : UIColor(white: 0.08, alpha: 0.45)
            alpha = isHighlighted ? 1.0 : 0.9
        }
    }
}

/// On-screen touch controls for kyu DOOM: left d-pad (move/strafe), RUN, turn
/// left/right buttons, FIRE, weapon 1/2 and restart. Multi-touch: every button
/// tracks its own touch and reports key down/up to `onKey`.
final class TouchControlsView: UIView {
    var onKey: ((Int32, Bool) -> Void)?

    private let upButton = TouchButton(title: "▲", keyCode: KyuKey.w, fontSize: 24)
    private let leftButton = TouchButton(title: "◀", keyCode: KyuKey.a, fontSize: 24)
    private let downButton = TouchButton(title: "▼", keyCode: KyuKey.s, fontSize: 24)
    private let rightButton = TouchButton(title: "▶", keyCode: KyuKey.d, fontSize: 24)
    private let runButton = TouchButton(title: "RUN", keyCode: KyuKey.shift, fontSize: 15)
    private let fireButton = TouchButton(title: "FIRE", keyCode: KyuKey.space, fontSize: 21)
    private let turnLeftButton = TouchButton(title: "↺", keyCode: KyuKey.q, fontSize: 24)
    private let turnRightButton = TouchButton(title: "↻", keyCode: KyuKey.e, fontSize: 24)
    private let weapon1Button = TouchButton(title: "1", keyCode: KyuKey.one, fontSize: 18)
    private let weapon2Button = TouchButton(title: "2", keyCode: KyuKey.two, fontSize: 18)
    private let restartButton = TouchButton(title: "R", keyCode: KyuKey.r, fontSize: 18)

    private var buttons: [TouchButton] = []
    private var pressedButtons = Set<ObjectIdentifier>()

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        backgroundColor = .clear
        buttons = [
            upButton, leftButton, downButton, rightButton, runButton,
            fireButton, turnLeftButton, turnRightButton,
            weapon1Button, weapon2Button, restartButton,
        ]
        for button in buttons {
            button.addTarget(self, action: #selector(touchDown(_:)), for: .touchDown)
            button.addTarget(
                self,
                action: #selector(touchUp(_:)),
                for: [.touchUpInside, .touchUpOutside, .touchCancel]
            )
            addSubview(button)
        }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    @objc private func touchDown(_ sender: TouchButton) {
        let id = ObjectIdentifier(sender)
        guard !pressedButtons.contains(id) else { return }
        pressedButtons.insert(id)
        onKey?(sender.keyCode, true)
    }

    @objc private func touchUp(_ sender: TouchButton) {
        let id = ObjectIdentifier(sender)
        guard pressedButtons.remove(id) != nil else { return }
        onKey?(sender.keyCode, false)
    }

    /// Release every held key (used when the game stops or the app backgrounds).
    func releaseAllKeys() {
        let held = pressedButtons
        pressedButtons.removeAll()
        for button in buttons where held.contains(ObjectIdentifier(button)) {
            onKey?(button.keyCode, false)
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let width = bounds.width
        let height = bounds.height
        guard width > 0, height > 0 else { return }

        let safe = safeAreaInsets
        let scale = min(max(height / 390.0, 0.75), 1.2)
        let pad: CGFloat = 14
        let gap: CGFloat = 8
        let keySize = floor(52 * scale)
        let clusterWidth = keySize * 3 + gap * 2
        let leftX = safe.left + pad
        let bottomY = height - safe.bottom - pad

        // Left: d-pad (W on top, A / S / D below) + RUN.
        let downY = bottomY - keySize
        let upY = downY - gap - keySize
        let midX = leftX + keySize + gap
        upButton.frame = CGRect(x: midX, y: upY, width: keySize, height: keySize)
        leftButton.frame = CGRect(x: leftX, y: downY, width: keySize, height: keySize)
        downButton.frame = CGRect(x: midX, y: downY, width: keySize, height: keySize)
        rightButton.frame = CGRect(
            x: leftX + clusterWidth - keySize,
            y: downY,
            width: keySize,
            height: keySize
        )

        let runWidth = floor(62 * scale)
        let runHeight = floor(44 * scale)
        runButton.frame = CGRect(
            x: leftX + clusterWidth + gap * 2,
            y: bottomY - runHeight,
            width: runWidth,
            height: runHeight
        )

        // Right: FIRE (round, big), turn buttons to its left, weapon/restart row above.
        let fireSize = floor(86 * scale)
        let rightX = width - safe.right - pad
        let fireFrame = CGRect(
            x: rightX - fireSize,
            y: bottomY - fireSize,
            width: fireSize,
            height: fireSize
        )
        fireButton.frame = fireFrame
        fireButton.layer.cornerRadius = fireSize / 2

        let turnWidth = floor(58 * scale)
        let turnHeight = floor(46 * scale)
        let turnX = fireFrame.minX - gap * 2 - turnWidth
        turnRightButton.frame = CGRect(
            x: turnX,
            y: bottomY - turnHeight,
            width: turnWidth,
            height: turnHeight
        )
        turnLeftButton.frame = CGRect(
            x: turnX,
            y: bottomY - turnHeight * 2 - gap,
            width: turnWidth,
            height: turnHeight
        )

        let small = floor(42 * scale)
        let restartX = rightX - small
        let smallY = fireFrame.minY - gap * 2 - small
        restartButton.frame = CGRect(x: restartX, y: smallY, width: small, height: small)
        weapon2Button.frame = CGRect(
            x: restartX - gap - small,
            y: smallY,
            width: small,
            height: small
        )
        weapon1Button.frame = CGRect(
            x: restartX - (gap + small) * 2,
            y: smallY,
            width: small,
            height: small
        )
    }
}
