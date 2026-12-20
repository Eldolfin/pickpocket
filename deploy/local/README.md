# Local always-on instance

A copy of the app that always runs the latest healthy `master`, at
http://localhost:8737, with songs in `~/.local/share/video-to-tab/work`.

- Docker (Colima on macOS) in single-node Swarm mode, stack `vtt`, service `vtt_app`
  ([stack.yml](stack.yml)), with a healthcheck on `/api/health`.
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

Jobs running in the old container are cut when it's replaced (re-run them).
