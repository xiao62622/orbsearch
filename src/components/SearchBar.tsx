import { ArrowRight, LoaderCircle, Search, X } from "lucide-react";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { getSearchSuggestions, isTauriRuntime } from "../api";

type SearchBarProps = {
  query: string;
  recentSearches: string[];
  isSearching: boolean;
  isComposing: boolean;
  onQueryChange: (query: string) => void;
  onCompositionChange: (isComposing: boolean) => void;
  onSearch: (query: string) => void;
};

const MAX_SUGGESTIONS = 7;
const SUGGESTION_DELAY = 200;

export function SearchBar({
  query,
  recentSearches,
  isSearching,
  isComposing,
  onQueryChange,
  onCompositionChange,
  onSearch,
}: SearchBarProps) {
  const input = useRef<HTMLInputElement>(null);
  const listId = useId();
  const [suggestionsOpen, setSuggestionsOpen] = useState(false);
  const [selectedTerm, setSelectedTerm] = useState("");
  const [onlineSuggestions, setOnlineSuggestions] = useState<{
    query: string;
    terms: string[];
  }>();
  const cleanQuery = query.trim();
  const expanded = suggestionsOpen && !isComposing && !!cleanQuery;
  const suggestions = expanded
    ? collectSuggestions(
        cleanQuery,
        recentSearches,
        onlineSuggestions?.query === cleanQuery ? onlineSuggestions.terms : [],
      )
    : [];
  const selectedIndex = suggestions.indexOf(selectedTerm);
  const selectedId = selectedIndex >= 0 ? `${listId}-${selectedIndex}` : undefined;

  useEffect(() => {
    return () => onCompositionChange(false);
  }, [onCompositionChange]);

  useEffect(() => {
    if (!expanded || !isTauriRuntime()) return;

    let active = true;
    const timer = window.setTimeout(async () => {
      try {
        const terms = await getSearchSuggestions(cleanQuery);
        if (active) setOnlineSuggestions({ query: cleanQuery, terms });
      } catch {
        // Matching local history remains available when the request fails.
      }
    }, SUGGESTION_DELAY);

    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [cleanQuery, expanded]);

  useEffect(() => {
    if (selectedId) {
      document.getElementById(selectedId)?.scrollIntoView?.({ block: "nearest" });
    }
  }, [selectedId]);

  function closeSuggestions() {
    setSuggestionsOpen(false);
    setSelectedTerm("");
  }

  function submit(term: string) {
    if (isComposing || !term) return;
    closeSuggestions();
    onSearch(term);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (isComposing || event.nativeEvent.isComposing || event.keyCode === 229) {
      if (event.key === "Escape") event.stopPropagation();
      return;
    }

    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp": {
        if (!cleanQuery) return;
        event.preventDefault();
        setSuggestionsOpen(true);
        if (!expanded) {
          return;
        }
        const nextIndex = event.key === "ArrowDown"
          ? (selectedIndex + 1) % suggestions.length
          : (selectedIndex > 0 ? selectedIndex : suggestions.length) - 1;
        setSelectedTerm(suggestions[nextIndex]);
        break;
      }
      case "Enter":
        event.preventDefault();
        submit(suggestions[selectedIndex] ?? cleanQuery);
        break;
      case "Escape":
        if (expanded) {
          event.preventDefault();
          closeSuggestions();
        }
        break;
    }
  }

  return (
    <form
      className="search-bar"
      role="search"
      onSubmit={(event) => {
        event.preventDefault();
        submit(cleanQuery);
      }}
    >
      <Search aria-hidden="true" size={18} />
      <input
        ref={input}
        role="combobox"
        aria-label="搜索关键词"
        aria-autocomplete="list"
        aria-expanded={expanded}
        aria-controls={expanded ? listId : undefined}
        aria-activedescendant={selectedId}
        autoComplete="off"
        autoFocus
        enterKeyHint="search"
        placeholder="输入关键词或网址"
        value={query}
        onChange={(event) => {
          setSelectedTerm("");
          setSuggestionsOpen(true);
          onQueryChange(event.target.value);
        }}
        onClick={() => setSuggestionsOpen(true)}
        onBlur={closeSuggestions}
        onCompositionStart={() => {
          setSelectedTerm("");
          setSuggestionsOpen(true);
          onCompositionChange(true);
        }}
        onCompositionEnd={() => onCompositionChange(false)}
        onKeyDown={handleKeyDown}
      />
      {query ? (
        <button
          className="search-clear"
          type="button"
          aria-label="清空关键词"
          title="清空"
          onClick={() => {
            closeSuggestions();
            onQueryChange("");
            input.current?.focus();
          }}
        >
          <X size={14} />
        </button>
      ) : null}
      <button
        className="search-submit"
        type="submit"
        aria-label="开始搜索"
        title="搜索"
        disabled={!cleanQuery || isSearching || isComposing}
      >
        {isSearching ? (
          <LoaderCircle className="spin" size={15} />
        ) : (
          <ArrowRight size={15} />
        )}
      </button>
      {expanded ? (
        <ul
          className="search-suggestions"
          id={listId}
          role="listbox"
          aria-label="搜索建议"
        >
          {suggestions.map((term, index) => (
            <li
              key={term}
              id={`${listId}-${index}`}
              className="search-suggestion"
              role="option"
              aria-selected={index === selectedIndex}
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => submit(term)}
            >
              <Search aria-hidden="true" size={15} />
              <span>{term}</span>
            </li>
          ))}
        </ul>
      ) : null}
    </form>
  );
}

function collectSuggestions(query: string, history: string[], online: string[]) {
  const match = query.toLowerCase();
  const seen = new Set([match]);
  const suggestions = [query];
  const matches = history.filter((term) => term.toLowerCase().includes(match));

  for (const candidate of [...matches, ...online]) {
    const term = candidate.trim();
    const key = term.toLowerCase();
    if (!term || seen.has(key)) continue;
    seen.add(key);
    suggestions.push(term);
    if (suggestions.length === MAX_SUGGESTIONS) break;
  }

  return suggestions;
}
