import QuartzCore
import UIKit

private let kyuStatusRunning: Int32 = 1
private let kyuStatusError: Int32 = 3

final class GameViewController: UIViewController {
    private let renderLayer = CALayer()
    private let controlsView = TouchControlsView(frame: .zero)
    private let statusLabel = UILabel()
    private let loadingLabel = UILabel()

    private var engine: KyuEngine?
    private var displayLink: CADisplayLink?

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black

        renderLayer.backgroundColor = UIColor.black.cgColor
        renderLayer.magnificationFilter = .nearest
        renderLayer.minificationFilter = .nearest
        renderLayer.contentsGravity = .resizeAspect
        renderLayer.frame = view.bounds
        view.layer.addSublayer(renderLayer)

        loadingLabel.translatesAutoresizingMaskIntoConstraints = false
        loadingLabel.text = "kyu DOOM\nзагрузка..."
        loadingLabel.textColor = .white
        loadingLabel.font = .monospacedSystemFont(ofSize: 16, weight: .bold)
        loadingLabel.numberOfLines = 0
        loadingLabel.textAlignment = .center
        view.addSubview(loadingLabel)

        statusLabel.translatesAutoresizingMaskIntoConstraints = false
        statusLabel.textColor = .white
        statusLabel.font = .monospacedSystemFont(ofSize: 13, weight: .regular)
        statusLabel.numberOfLines = 0
        statusLabel.textAlignment = .center
        statusLabel.backgroundColor = UIColor(white: 0, alpha: 0.75)
        statusLabel.layer.cornerRadius = 8
        statusLabel.layer.masksToBounds = true
        statusLabel.isHidden = true
        view.addSubview(statusLabel)

        controlsView.translatesAutoresizingMaskIntoConstraints = false
        controlsView.onKey = { [weak self] code, down in
            self?.engine?.setKey(code, down: down)
        }
        view.addSubview(controlsView)

        NSLayoutConstraint.activate([
            loadingLabel.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            loadingLabel.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            statusLabel.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            statusLabel.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            statusLabel.leadingAnchor.constraint(
                greaterThanOrEqualTo: view.safeAreaLayoutGuide.leadingAnchor,
                constant: 24
            ),
            statusLabel.trailingAnchor.constraint(
                lessThanOrEqualTo: view.safeAreaLayoutGuide.trailingAnchor,
                constant: -24
            ),
            controlsView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            controlsView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            controlsView.topAnchor.constraint(equalTo: view.topAnchor),
            controlsView.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])

        let center = NotificationCenter.default
        center.addObserver(
            self,
            selector: #selector(appDidEnterBackground),
            name: UIApplication.didEnterBackgroundNotification,
            object: nil
        )
        center.addObserver(
            self,
            selector: #selector(appWillEnterForeground),
            name: UIApplication.willEnterForegroundNotification,
            object: nil
        )
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        renderLayer.frame = view.bounds
        CATransaction.commit()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        UIApplication.shared.isIdleTimerDisabled = true
        startIfNeeded()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        UIApplication.shared.isIdleTimerDisabled = false
        stopEngine()
    }

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    private func startIfNeeded() {
        guard engine == nil else { return }
        guard let url = Bundle.main.url(forResource: "doom", withExtension: "kyu") else {
            showError("doom.kyu не найден в бандле приложения")
            return
        }
        let source: String
        do {
            source = try String(contentsOf: url, encoding: .utf8)
        } catch {
            showError("не удалось прочитать doom.kyu: \(error.localizedDescription)")
            return
        }
        guard let engine = KyuEngine() else {
            showError("не удалось создать движок kyu")
            return
        }
        statusLabel.isHidden = true
        loadingLabel.isHidden = false
        self.engine = engine
        let rc = engine.start(source: source)
        if rc != 0 {
            showError("kyu_app_start завершился с кодом \(rc)")
            return
        }
        startDisplayLink()
    }

    private func stopEngine() {
        stopDisplayLink()
        controlsView.releaseAllKeys()
        engine?.stop()
        engine = nil
    }

    private func startDisplayLink() {
        guard displayLink == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    private func stopDisplayLink() {
        displayLink?.invalidate()
        displayLink = nil
    }

    @objc private func tick() {
        guard let engine = engine else { return }
        if let image = engine.pollFrame() {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            renderLayer.contents = image
            CATransaction.commit()
            if !loadingLabel.isHidden {
                loadingLabel.isHidden = true
            }
        }
        let status = engine.status
        if status == kyuStatusError {
            stopDisplayLink()
            showError(engine.lastError ?? "неизвестная ошибка kyu")
        } else if status != kyuStatusRunning {
            // The script ended (normally only after kyu_app_stop).
            stopDisplayLink()
        }
    }

    private func showError(_ message: String) {
        loadingLabel.isHidden = true
        statusLabel.text = "  Ошибка kyu:\n\(message)  "
        statusLabel.isHidden = false
    }

    @objc private func appDidEnterBackground() {
        stopEngine()
    }

    @objc private func appWillEnterForeground() {
        startIfNeeded()
    }
}
