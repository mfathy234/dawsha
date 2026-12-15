import { runJsonJob, type JsonJob } from '../../shared/jsonTools'

self.onmessage = (event: MessageEvent<JsonJob>) => {
  self.postMessage(runJsonJob(event.data))
}
