# Local always-on instance

A copy of the app that always runs the latest healthy `main`, at
http://localhost:8737, with songs in `~/.local/share/pickpocket/work`.

- Docker (Colima on macOS) in single-node Swarm mode, stack `vtt` ([stack.yml](stack.yml)):
  `vtt_app` (the app, healthcheck on `/api/songs`; it keeps serving 5 s after a stop so the switch drops no request) behind `vtt_proxy`, an nginx that owns
  port 8737 and forwards to the healthy app container(s) found through Swarm's DNS
  ([nginx.conf](nginx.conf); Swarm's own routing mesh doesn't work in Colima's VM).
- A launchd agent runs [watch.sh](watch.sh): every 30 s, [deploy.sh](deploy.sh) fetches
  `main` and, for a new commit, builds `pickpocket:<sha>` and updates the service.
- Blue/green: `start-first` updates start the new container next to the old one and
  switch only once it is healthy; a new version that doesn't become healthy is rolled
  back automatically, so the running instance is always a healthy one. A failed build
  leaves the running version untouched.

Setup, once: `deploy/local/install.sh`. It also takes over an instance installed as
`video-to-tab`: stops its watcher, moves its data to `~/.local/share/pickpocket` and
restarts it from there. Then:

    tail -f ~/.local/share/pickpocket/deploy.log    # what got deployed
    docker service ps vtt_app                          # tasks, health, rollbacks
    deploy/local/deploy.sh <sha>                       # pin another commit (the watcher
                                                       # moves to newer main commits)
    launchctl bootout gui/$(id -u)/com.eldolfin.pickpocket.deploy   # stop the watcher
    docker stack rm vtt                                # stop the app

Jobs running in the old container are cut when it's replaced (re-run them). A commit
that fails to build or to become healthy is not retried (`~/.local/share/pickpocket/failed/`);
the build log is `~/.local/share/pickpocket/build.log`.
