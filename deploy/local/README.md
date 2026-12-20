# Local always-on instance

A copy of the app that always runs the latest healthy `master`, at
http://localhost:8737, with songs in `~/.local/share/video-to-tab/work`.

- Docker (Colima on macOS) in single-node Swarm mode, stack `vtt` ([stack.yml](stack.yml)):
  `vtt_app` (the app, healthcheck on `/api/songs`; it keeps serving 5 s after a stop so the switch drops no request) behind `vtt_proxy`, an nginx that owns
  port 8737 and forwards to the healthy app container(s) found through Swarm's DNS
  ([nginx.conf](nginx.conf); Swarm's own routing mesh doesn't work in Colima's VM).
- A launchd agent runs [watch.sh](watch.sh): every 30 s, [deploy.sh](deploy.sh) fetches
  `master` and, for a new commit, builds `video-to-tab:<sha>` and updates the service.
- Blue/green: `start-first` updates start the new container next to the old one and
  switch only once it is healthy; a new version that doesn't become healthy is rolled
  back automatically, so the running instance is always a healthy one. A failed build
  leaves the running version untouched.

Setup, once: `deploy/local/install.sh`. Then:

    tail -f ~/.local/share/video-to-tab/deploy.log    # what got deployed
    docker service ps vtt_app                          # tasks, health, rollbacks
    deploy/local/deploy.sh <sha>                       # pin another commit (the watcher
                                                       # moves to newer master commits)
    launchctl bootout gui/$(id -u)/com.eldolfin.video-to-tab.deploy   # stop the watcher
    docker stack rm vtt                                # stop the app

Jobs running in the old container are cut when it's replaced (re-run them). A commit
that fails to build or to become healthy is not retried (`~/.local/share/video-to-tab/failed/`);
the build log is `~/.local/share/video-to-tab/build.log`.
