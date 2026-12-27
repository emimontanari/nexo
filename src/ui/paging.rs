//! What a list with "Cargar más" ([`super::LoadMoreFooter`]) shows of one
//! query and does with it, without the browser: the rows (each once), the
//! latest total, where the next page starts (the server's cursor: the only
//! thing that ends the list), the page on its way and the one that failed.
//! The directory, the people of a value and the people an audience reaches
//! share it.

use uuid::Uuid;

/// One page as the server answers it.
pub trait Page {
    type Row;
    /// Where a page starts.
    type Cursor: Clone + PartialEq;

    /// What tells a row from another: it is shown once.
    fn row_id(row: &Self::Row) -> Uuid;

    /// Its rows, everybody the query keeps, and where the next page starts
    /// (`None`: this is the last one).
    fn into_parts(self) -> (Vec<Self::Row>, u64, Option<Self::Cursor>);
}

/// The rows shown of query `Q`, read in pages `P`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paging<Q, P: Page> {
    query: Q,
    rows: Vec<P::Row>,
    total: u64,
    next: Option<P::Cursor>,
    /// The page on its way: where it starts.
    loading: Option<P::Cursor>,
    /// The page that could not be read: where it starts and why.
    failed: Option<(P::Cursor, String)>,
}

impl<Q: PartialEq, P: Page> Paging<Q, P> {
    /// The first page of `query`.
    pub fn new(query: Q, first: P) -> Self {
        let (rows, total, next) = first.into_parts();
        Self {
            query,
            rows,
            total,
            next,
            loading: None,
            failed: None,
        }
    }

    /// The query these rows belong to.
    pub fn query(&self) -> &Q {
        &self.query
    }

    /// The rows shown, in order.
    pub fn rows(&self) -> &[P::Row] {
        &self.rows
    }

    /// The total of the latest answer.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Whether the server said a next page exists.
    pub fn has_more(&self) -> bool {
        self.next.is_some()
    }

    /// Whether a page is on its way.
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Why the last page could not be read, until it is read.
    pub fn failed(&self) -> Option<&str> {
        self.failed.as_ref().map(|(_, text)| text.as_str())
    }

    /// "Cargar más" (or "Reintentar" after a failure): where the page to
    /// ask for starts — the failed one again, or the next one — now on its
    /// way. `None` while one is on its way, or when there is nothing to ask.
    pub fn ask(&mut self) -> Option<P::Cursor> {
        if self.loading.is_some() {
            return None;
        }
        let after = match &self.failed {
            Some((after, _)) => after.clone(),
            None => self.next.clone()?,
        };
        self.loading = Some(after.clone());
        Some(after)
    }

    /// The answer to the page asked after `after`, arriving while the screen
    /// shows the query `current` (`None`: it is closed): an answer nobody
    /// waits for changes nothing; one for a query that changed meanwhile
    /// only ends the request; a page appends the rows not shown yet and
    /// brings the total and the next page; a refusal keeps every row and
    /// the same page to retry.
    pub fn answered<'a>(
        &mut self,
        after: &P::Cursor,
        current: impl Into<Option<&'a Q>>,
        answer: Result<P, String>,
    ) where
        Q: 'a,
    {
        if self.loading.as_ref() != Some(after) {
            return;
        }
        self.loading = None;
        if current.into() != Some(&self.query) {
            return;
        }
        match answer {
            Ok(page) => {
                let (rows, total, next) = page.into_parts();
                for row in rows {
                    let id = P::row_id(&row);
                    if !self.rows.iter().any(|seen| P::row_id(seen) == id) {
                        self.rows.push(row);
                    }
                }
                self.total = total;
                self.next = next;
                self.failed = None;
            }
            Err(text) => self.failed = Some((after.clone(), text)),
        }
    }
}
