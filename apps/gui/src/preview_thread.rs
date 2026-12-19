//! The preview thread (AD-16): the latest request wins, a burst of changes
//! renders once, a superseded render is cancelled and its result dropped, and
//! the rendered pages live in a bounded cache.
//!
//! A view asks with [`Command::Preview`]; the window hands it to [`Previews`]
//! at once, so that it never queues behind the backend worker. A superseded or
//! cancelled request gets no reply.
//!
//! [`Command::Preview`]: crate::worker::Command::Preview

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use wl_backend_api::{CancelToken, PreviewPages, PreviewRequest};

use crate::messages::Failure;
use crate::worker::RequestTag;

/// How long the requests must be quiet before one is rendered.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

const CACHE_PAGES: usize = 32;
const CACHE_BYTES: usize = 256 << 20;

struct Pending {
    tag: RequestTag,
    request: PreviewRequest,
    since: Instant,
}

#[derive(Default)]
struct Slot {
    pending: Option<Pending>,
    /// Cancels the render in progress.
    running: Option<CancelToken>,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    changed: Condvar,
}

/// The one slot between the window and the preview thread.
#[derive(Clone, Default)]
pub struct Previews(Arc<Shared>);

impl Previews {
    /// Replaces whatever is waiting or being rendered.
    pub fn submit(&self, tag: RequestTag, request: PreviewRequest) {
        self.change(|slot| {
            slot.pending = Some(Pending {
                tag,
                request,
                since: Instant::now(),
            });
        });
    }

    /// Drops the waiting request and stops the render in progress.
    pub fn cancel(&self) {
        self.change(|slot| slot.pending = None);
    }

    /// Ends [`Self::serve`].
    pub fn close(&self) {
        self.change(|slot| {
            slot.pending = None;
            slot.closed = true;
        });
    }

    fn change(&self, change: impl FnOnce(&mut Slot)) {
        let mut slot = self.slot();
        if let Some(running) = &slot.running {
            running.cancel();
        }
        change(&mut slot);
        self.0.changed.notify_all();
    }

    /// Every change is a single step, so a poisoned lock holds a usable slot.
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.0.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Renders one request at a time until closed.
    pub fn serve(
        &self,
        debounce: Duration,
        render: impl Fn(&PreviewRequest, &CancelToken) -> wl_backend_api::Result<PreviewPages>,
        deliver: impl Fn(RequestTag, Result<PreviewPages, Failure>),
    ) {
        while let Some((pending, cancel)) = self.next(debounce) {
            let result = render(&pending.request, &cancel).map_err(Failure::from);
            self.slot().running = None;
            // Cancelled by a newer request, by the view or by closing.
            if !cancel.is_cancelled() {
                deliver(pending.tag, result);
            }
        }
    }

    /// Waits for a request that has been quiet for `debounce`.
    fn next(&self, debounce: Duration) -> Option<(Pending, CancelToken)> {
        let mut slot = self.slot();
        loop {
            if slot.closed {
                return None;
            }
            let quiet = (slot.pending.as_ref())
                .map(|pending| debounce.saturating_sub(pending.since.elapsed()));
            slot = match quiet {
                Some(Duration::ZERO) => {
                    let pending = slot.pending.take()?;
                    let cancel = CancelToken::default();
                    slot.running = Some(cancel.clone());
                    return Some((pending, cancel));
                }
                Some(wait) => {
                    let woken = self.0.changed.wait_timeout(slot, wait);
                    woken.unwrap_or_else(PoisonError::into_inner).0
                }
                None => {
                    let woken = self.0.changed.wait(slot);
                    woken.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
    }
}

/// Which preview a view waits for; a reply for any other one is stale.
#[derive(Debug, Default)]
pub struct Expected(Option<RequestTag>);

impl Expected {
    pub fn ask(&mut self, tag: RequestTag) {
        self.0 = Some(tag);
    }

    pub fn is_waiting(&self) -> bool {
        self.0.is_some()
    }

    /// `true` once, for the latest request only.
    pub fn accept(&mut self, tag: RequestTag) -> bool {
        self.0.take_if(|expected| *expected == tag).is_some()
    }
}

/// Rendered pages, the least recently used leaving first, within a bound on
/// their number and on their bytes.
pub struct PageCache<K, V> {
    /// Oldest use first.
    entries: VecDeque<(K, V, usize)>,
    bytes: usize,
    max_pages: usize,
    max_bytes: usize,
}

impl<K: PartialEq, V> Default for PageCache<K, V> {
    fn default() -> Self {
        Self::new(CACHE_PAGES, CACHE_BYTES)
    }
}

impl<K: PartialEq, V> PageCache<K, V> {
    pub fn new(max_pages: usize, max_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            max_pages,
            max_bytes,
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        let entry = self.take(key)?;
        self.put(entry);
        self.entries.back().map(|(_, value, _)| value)
    }

    /// `false`, changing nothing, for a page no eviction could make room for.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> bool {
        if self.max_pages == 0 || bytes > self.max_bytes {
            return false;
        }
        self.take(&key);
        while self.entries.len() >= self.max_pages || self.bytes > self.max_bytes - bytes {
            let Some((_, _, freed)) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= freed;
        }
        self.put((key, value, bytes));
        true
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    fn take(&mut self, key: &K) -> Option<(K, V, usize)> {
        let found = self.entries.iter().position(|(held, _, _)| held == key)?;
        let entry = self.entries.remove(found)?;
        self.bytes -= entry.2;
        Some(entry)
    }

    fn put(&mut self, entry: (K, V, usize)) {
        self.bytes += entry.2;
        self.entries.push_back(entry);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver};
    use std::thread;

    use wl_backend_api::{DocumentType, Language, PreviewSource};

    use super::*;
    use crate::worker::Tags;

    const WAIT: Duration = Duration::from_secs(10);

    fn request(page: u32) -> PreviewRequest {
        PreviewRequest {
            source: PreviewSource::Sample(DocumentType::Invoice),
            doc_type: None,
            period: None,
            template: None,
            params: None,
            language: Language::En,
            first_page: page,
            last_page: page,
            pixels_per_pt: "1".to_owned(),
        }
    }

    /// A rendered answer that says which request it was for.
    fn pages(page: u32) -> PreviewPages {
        PreviewPages {
            page_count: page,
            draft: true,
            pages: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Serves `previews` on a thread and returns what it delivers.
    fn serving(
        previews: &Previews,
        debounce: Duration,
        render: impl Fn(u32, &CancelToken) + Send + 'static,
    ) -> Receiver<(RequestTag, u32)> {
        let (sender, receiver) = mpsc::channel();
        let previews = previews.clone();
        thread::spawn(move || {
            previews.serve(
                debounce,
                |request, cancel| {
                    render(request.first_page, cancel);
                    Ok(pages(request.first_page))
                },
                |tag, result| {
                    let count = result.expect("pages").page_count;
                    sender.send((tag, count)).expect("a listener");
                },
            );
        });
        receiver
    }

    #[test]
    fn fr_tpl_10_preview_latest_generation_wins() {
        let (previews, mut tags) = (Previews::default(), Tags::default());
        let (old, new) = (tags.next("preview"), tags.next("preview"));
        previews.submit(old, request(1));
        previews.submit(new, request(2));
        let delivered = serving(&previews, Duration::ZERO, |_, _| {});

        assert_eq!(delivered.recv_timeout(WAIT), Ok((new, 2)));
        previews.close();
        assert!(delivered.recv_timeout(WAIT).is_err(), "nothing else");
    }

    #[test]
    fn fr_tpl_10_a_superseded_render_is_cancelled_and_its_result_dropped() {
        let (previews, mut tags) = (Previews::default(), Tags::default());
        let (started, running) = mpsc::channel();
        let delivered = serving(&previews, Duration::ZERO, move |page, cancel| {
            if page == 1 {
                started.send(()).expect("a listener");
                let deadline = Instant::now() + WAIT;
                while !cancel.is_cancelled() {
                    assert!(Instant::now() < deadline, "never cancelled");
                    thread::sleep(Duration::from_millis(1));
                }
            }
        });
        previews.submit(tags.next("preview"), request(1));
        running.recv_timeout(WAIT).expect("the first render");

        let new = tags.next("preview");
        previews.submit(new, request(2));

        assert_eq!(delivered.recv_timeout(WAIT), Ok((new, 2)));
        previews.close();
    }

    #[test]
    fn fr_tpl_10_changes_within_the_debounce_render_once() {
        assert_eq!(DEBOUNCE, Duration::from_millis(300));
        let (previews, mut tags) = (Previews::default(), Tags::default());
        let renders = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&renders);
        let delivered = serving(&previews, Duration::from_millis(200), move |_, _| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let submitted = Instant::now();
        previews.submit(tags.next("preview"), request(1));
        let new = tags.next("preview");
        previews.submit(new, request(2));

        assert_eq!(delivered.recv_timeout(WAIT), Ok((new, 2)));
        assert!(submitted.elapsed() >= Duration::from_millis(200));
        assert_eq!(renders.load(Ordering::SeqCst), 1);
        previews.close();
    }

    #[test]
    fn fr_tpl_10_a_cancelled_preview_delivers_nothing() {
        let (previews, mut tags) = (Previews::default(), Tags::default());
        previews.submit(tags.next("preview"), request(1));
        previews.cancel();
        let delivered = serving(&previews, Duration::ZERO, |_, _| {});
        thread::sleep(Duration::from_millis(50));
        previews.close();

        assert!(delivered.recv_timeout(WAIT).is_err());
    }

    #[test]
    fn fr_tpl_10_a_view_accepts_only_the_reply_it_waits_for() {
        let mut tags = Tags::default();
        let (old, new) = (tags.next("preview"), tags.next("preview"));
        let mut expected = Expected::default();
        expected.ask(old);
        expected.ask(new);

        assert!(!expected.accept(old), "a stale result is dropped");
        assert!(expected.is_waiting());
        assert!(expected.accept(new));
        assert!(!expected.accept(new), "one reply each");
    }

    #[test]
    fn fr_tpl_10_the_cache_evicts_the_least_recently_used_beyond_its_page_bound() {
        let mut cache = PageCache::new(2, 100);
        assert!(cache.insert(1, "one", 10));
        assert!(cache.insert(2, "two", 10));
        assert_eq!(cache.get(&1), Some(&"one"));
        assert!(cache.insert(3, "three", 10));

        assert_eq!(cache.get(&2), None);
        assert_eq!(cache.get(&1), Some(&"one"));
        assert_eq!(cache.get(&3), Some(&"three"));
        assert_eq!((cache.len(), cache.bytes()), (2, 20));
    }

    #[test]
    fn fr_tpl_10_the_cache_evicts_beyond_its_byte_bound() {
        let mut cache = PageCache::new(32, 100);
        assert!(cache.insert(1, "one", 60));
        assert!(cache.insert(2, "two", 30));
        assert!(cache.insert(2, "two again", 50));
        assert_eq!(cache.get(&1), None);
        assert_eq!((cache.len(), cache.bytes()), (1, 50));

        assert!(!cache.insert(3, "too large", 101));
        assert_eq!(cache.get(&2), Some(&"two again"), "nothing was evicted");
    }

    #[test]
    fn fr_tpl_10_the_default_cache_holds_32_pages_of_256_mib() {
        let mut cache = PageCache::default();
        for page in 0..40_u32 {
            assert!(cache.insert(page, page, 1));
        }
        assert_eq!(cache.len(), 32);
        assert!(!cache.insert(99, 99, (256 << 20) + 1));
        assert!(cache.insert(99, 99, 256 << 20));
        assert_eq!(cache.len(), 1);
    }
}
